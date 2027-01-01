//! Dog Ear's on-device Phonon model. Only fixed asset names cross the network.
//! A bounded queue keeps synthesis off the UI thread and near the playhead.
use ptts::{
    checkpoint::{Checkpoint, ResolveOptions},
    preprocess::Lang,
    synth::{Quant, SpeechOptions, Synth},
};
use sha2::{Digest, Sha256};
use std::{
    ffi::{c_char, CString},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, Receiver, SyncSender},
        Arc, Mutex,
    },
};

extern "C" {
    fn de_voice(name: *const c_char, destination: *const c_char) -> i32;
}

pub enum Message {
    Progress(Option<u32>),
    Audio {
        wav: Vec<u8>,
        start: usize,
        end: usize,
    },
    End,
    Login,
    Failed,
}

pub struct Job {
    pub messages: Receiver<Message>,
    stop: Arc<AtomicBool>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

type Result<T> = std::result::Result<T, Message>;
static WORKER: Mutex<()> = Mutex::new(());

fn valid(file: &Path, hash: &str) -> bool {
    let Ok(mut f) = fs::File::open(file) else {
        return false;
    };
    let mut sha = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => sha.update(&buf[..n]),
            Err(_) => return false,
        }
    }
    let mut hex = String::new();
    for b in sha.finalize() {
        use std::fmt::Write;
        write!(hex, "{b:02x}").unwrap();
    }
    hex == hash
}

fn fetch(name: &str, dest: &Path) -> Result<()> {
    let key = CString::new(name).map_err(|_| Message::Failed)?;
    let path = CString::new(dest.as_os_str().as_encoded_bytes()).map_err(|_| Message::Failed)?;
    match unsafe { de_voice(key.as_ptr(), path.as_ptr()) } {
        200 => Ok(()),
        401 | 403 => Err(Message::Login),
        _ => Err(Message::Failed),
    }
}

struct Work {
    root: PathBuf,
    voice: String,
    send: SyncSender<Message>,
    stop: Arc<AtomicBool>,
}
impl Work {
    fn active(&self) -> Result<()> {
        if self.stop.load(Ordering::Relaxed) {
            Err(Message::Failed)
        } else {
            Ok(())
        }
    }
    fn send(&self, msg: Message) -> Result<()> {
        self.send.send(msg).map_err(|_| Message::Failed)
    }
    fn prepare(&self) -> Result<Synth> {
        let hashes: serde_json::Value =
            serde_json::from_str(include_str!("phonon.json")).map_err(|_| Message::Failed)?;
        let speaker = format!("{}.safetensors", self.voice);
        fs::create_dir_all(&self.root).map_err(|_| Message::Failed)?;
        let tmp = self.root.join(format!("download-{}", std::process::id()));
        let part = tmp.with_extension("part");
        for name in ["config.json", "tokenizer.json", &speaker, "model.gguf"] {
            self.active()?;
            let hash = hashes[name].as_str().ok_or(Message::Failed)?;
            let dest = self.root.join(name);
            if valid(&dest, hash) {
                continue;
            }
            self.send(Message::Progress(Some(0)))?;
            let outcome = (|| {
                if name == "model.gguf" {
                    let mut file = fs::File::create(&tmp).map_err(|_| Message::Failed)?;
                    for i in 0..3 {
                        self.active()?;
                        fetch(&format!("{name}.{i}"), &part)?;
                        let mut data = fs::File::open(&part).map_err(|_| Message::Failed)?;
                        io::copy(&mut data, &mut file).map_err(|_| Message::Failed)?;
                        self.send(Message::Progress(Some(((i + 1) * 37).min(99))))?;
                    }
                    file.flush().map_err(|_| Message::Failed)?;
                } else {
                    fetch(name, &tmp)?;
                }
                if !valid(&tmp, hash) {
                    return Err(Message::Failed);
                }
                fs::rename(&tmp, dest).map_err(|_| Message::Failed)
            })();
            let _ = fs::remove_file(&part);
            let _ = fs::remove_file(&tmp);
            outcome?;
        }
        self.send(Message::Progress(None))?;
        let checkpoint = Checkpoint::locate(
            self.root.to_str().ok_or(Message::Failed)?,
            ResolveOptions {
                quant: Quant::Q80,
                weights: Some("model.gguf"),
            },
        )
        .map_err(report)?;
        checkpoint
            .builder(Lang::En)
            .add_voice(&self.voice, self.root.join(speaker))
            .build()
            .map_err(report)
    }
    fn run(&self, text: &str, starts: &[usize], mut start: usize) -> Result<()> {
        let _lock = WORKER.lock().unwrap_or_else(|e| e.into_inner());
        self.active()?;
        let engine = self.prepare()?;
        let opts = SpeechOptions::default().voice(&self.voice);
        while start < text.len() {
            self.active()?;
            // Preserve reader.ts's paragraph grouping and avoid isolated short lines.
            let next = starts.partition_point(|&at| at <= start);
            let end = starts.get(next).map_or(text.len(), |at| at - 2);
            if start >= end {
                start = end + 2;
                continue;
            }
            let passage = &text[start..end];
            if !passage.trim().is_empty() {
                let mut pcm = Vec::new();
                for chunk in engine.stream_with(passage, &opts).map_err(report)? {
                    self.active()?;
                    pcm.extend(chunk.map_err(report)?);
                }
                if pcm.is_empty() {
                    return Err(Message::Failed);
                }
                let mut wav = Vec::new();
                ptts::wav::write_pcm_as_wav(&mut wav, &pcm, engine.sample_rate(), 1)
                    .map_err(|_| Message::Failed)?;
                self.send(Message::Audio { wav, start, end })?;
            }
            start = end + 2;
        }
        self.send(Message::End)
    }
}
fn report(error: ptts::Error) -> Message {
    eprintln!("Phonon: {error}");
    Message::Failed
}
pub fn start(root: PathBuf, voice: String, text: String, starts: Vec<usize>, offset: usize) -> Job {
    let (send, messages) = sync_channel(2);
    let stop = Arc::new(AtomicBool::new(false));
    let worker = Work {
        root,
        voice,
        send,
        stop: stop.clone(),
    };
    std::thread::spawn(move || {
        if let Err(message) = worker.run(&text, &starts, offset) {
            let _ = worker.send(message);
        }
    });
    Job { messages, stop }
}

#[test]
#[ignore = "needs a verified Phonon cache in DOGEAR_TEST_VOICE"]
fn render_cached_speakers() {
    let cache = PathBuf::from(std::env::var_os("DOGEAR_TEST_VOICE").unwrap());
    for voice in dogear_core::shelf::VOICES {
        let text = "Earlier words. Stooping down so as the branches wouldn’t scrape our heads.";
        let start = text.find("Stooping").unwrap();
        let now = std::time::Instant::now();
        let job = self::start(cache.clone(), voice.id.into(), text.into(), vec![0], start);
        assert!(matches!(job.messages.recv(), Ok(Message::Progress(None))));
        let Ok(Message::Audio {
            wav,
            start: at,
            end,
        }) = job.messages.recv()
        else {
            panic!("no narration")
        };
        assert_eq!((at, end), (start, text.len()));
        assert!(wav.starts_with(b"RIFF") && wav.len() > 48000);
        println!("{}: {} bytes in {:?}", voice.id, wav.len(), now.elapsed());
        assert!(matches!(job.messages.recv(), Ok(Message::End)));
    }
}
