// Main-thread bridge to macOS. The Rust host polls a snapshot, so no delegate
// ever reenters the widget tree or borrows the library during a command.
#import <AppKit/AppKit.h>
#import <AVFoundation/AVFoundation.h>

@interface Narrator : NSObject <AVSpeechSynthesizerDelegate>
@property(nonatomic,strong) AVSpeechSynthesizer *synth;
@property(nonatomic,strong) AVSpeechUtterance *utterance;
@property(nonatomic) NSUInteger previous, bytes;
@property(nonatomic) BOOL finished;
@end

@implementation Narrator
- (void)speechSynthesizer:(AVSpeechSynthesizer *)synth willSpeakRangeOfSpeechString:(NSRange)range utterance:(AVSpeechUtterance *)u {
    if (u != self.utterance || range.location < self.previous) return;
    NSRange delta = NSMakeRange(self.previous, range.location-self.previous);
    self.bytes += [[u.speechString substringWithRange:delta] lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
    self.previous = range.location;
}
- (void)speechSynthesizer:(AVSpeechSynthesizer *)synth didFinishSpeechUtterance:(AVSpeechUtterance *)u {
    if (u == self.utterance) self.finished = YES;
}
- (void)stop {
    self.synth.delegate = nil;
    [self.synth stopSpeakingAtBoundary:AVSpeechBoundaryImmediate];
}
@end

static Narrator *reader, *sample;
static AVPlayer *player;
static id endObserver, errorObserver;
static int status;
static double speed;
static BOOL paused;

void de_stop(void) {
    [reader stop]; reader = nil;
    [player pause]; player = nil;
    if (endObserver) [NSNotificationCenter.defaultCenter removeObserver:endObserver];
    if (errorObserver) [NSNotificationCenter.defaultCenter removeObserver:errorObserver];
    endObserver = nil; errorObserver = nil;
    status = 0; paused = NO;
}

void de_speak(const char *text, const char *locale, double rate, int preview) {
    Narrator *n = [Narrator new];
    n.synth = [AVSpeechSynthesizer new];
    n.synth.delegate = n;
    n.utterance = [AVSpeechUtterance speechUtteranceWithString:@(text)];
    n.utterance.voice = [AVSpeechSynthesisVoice voiceWithLanguage:@(locale)];
    n.utterance.rate = MIN(AVSpeechUtteranceMaximumSpeechRate, rate * AVSpeechUtteranceDefaultSpeechRate);
    if (preview) { [sample stop]; sample = n; }
    else { de_stop(); reader = n; status = 1; }
    [n.synth speakUtterance:n.utterance];
}

void de_stop_sample(void) { [sample stop]; sample = nil; }
int de_sample_done(void) { return sample.finished; }

void de_play(const char *source, double at, double rate, int local) {
    de_stop();
    NSURL *url = local ? [NSURL fileURLWithPath:@(source)] : [NSURL URLWithString:@(source)];
    if (!url) { status = -1; return; }
    player = [AVPlayer playerWithURL:url];
    speed = rate;
    NSNotificationCenter *nc = NSNotificationCenter.defaultCenter;
    endObserver = [nc addObserverForName:AVPlayerItemDidPlayToEndTimeNotification object:player.currentItem queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *note) {
        if (player.currentItem == note.object) status = 3;
    }];
    errorObserver = [nc addObserverForName:AVPlayerItemFailedToPlayToEndTimeNotification object:player.currentItem queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *note) {
        if (player.currentItem == note.object) status = -1;
    }];
    if (at > 0) [player seekToTime:CMTimeMakeWithSeconds(at,600)];
    player.rate = rate;
    status = 1;
}

void de_pause(int pause) {
    paused = pause;
    if (pause) {
        [reader.synth pauseSpeakingAtBoundary:AVSpeechBoundaryImmediate];
        [player pause];
    } else {
        [reader.synth continueSpeaking];
        player.rate = speed;
    }
}
void de_seek(double pos) { [player seekToTime:CMTimeMakeWithSeconds(pos,600)]; }
void de_rate(double rate) { speed = rate; if (!paused) player.rate = rate; }

// 0 idle, 1 preparing, 2 playing, 3 complete, 4 paused, -1 error
int de_poll(double *position, double *duration) {
    if (status == 3 || status == -1 || !status) return status;
    if (paused) return 4;
    if (reader) {
        *position = reader.bytes;
        return reader.finished ? 3 : 2;
    }
    if (player.currentItem.status == AVPlayerItemStatusFailed || player.status == AVPlayerStatusFailed) return -1;
    if (player.timeControlStatus != AVPlayerTimeControlStatusPlaying) return 1;
    *position = CMTimeGetSeconds(player.currentTime);
    *duration = CMTimeGetSeconds(player.currentItem.duration);
    return 2;
}

static NSString *picked;
void de_pick(void) {
    NSOpenPanel *panel = NSOpenPanel.openPanel;
    panel.allowsMultipleSelection = YES;
    [panel beginWithCompletionHandler:^(NSModalResponse result) {
        NSArray *paths = result == NSModalResponseOK ? [panel.URLs valueForKey:@"path"] : @[];
        picked = [[NSString alloc] initWithData:[NSJSONSerialization dataWithJSONObject:paths options:0 error:nil] encoding:NSUTF8StringEncoding];
    }];
}
const char *de_paths(void) { return picked.UTF8String; }
void de_clear_paths(void) { picked = nil; }
