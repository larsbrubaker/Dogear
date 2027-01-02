import { prepare, type Book } from "./epub";

type Item = {
  row: HTMLElement;
  status: HTMLElement;
  book?: Book;
  saved?: boolean;
};

async function upload(account: string, book: Book) {
  const result = await fetch("/api/play/dogear", {
    method: "POST",
    credentials: "same-origin",
    redirect: "error",
    headers: {
      "Content-Type": "application/json",
      "X-Dogear-Account": account,
    },
    body: JSON.stringify(book),
  });
  if (result.status === 401 || result.status === 403)
    throw Error("Sign in again to upload");
  if (result.status === 409) throw Error("Library limit reached (50 books)");
  if (result.status === 413) throw Error("Book too large");
  if (!result.ok || !/^private-[a-f0-9]{64}$/.test(await result.text()))
    throw Error("Couldn’t save. Try again.");
}

export function uploadBooks(account: string, library: () => void) {
  const dlg = document.querySelector<HTMLDialogElement>("#epub")!;
  if (dlg.open) return;
  const picker = dlg.querySelector("input")!;
  const list = dlg.querySelector("ul")!;
  const hint = dlg.querySelector("p")!;
  const choose = dlg.querySelector<HTMLButtonElement>(".choose")!;
  const cancel = dlg.querySelector<HTMLButtonElement>(".cancel")!;
  const send = dlg.querySelector<HTMLButtonElement>(".send")!;
  const items = new Set<Item>();
  let busy = false;
  const saved = () => [...items].filter((i) => i.saved).length;
  const pending = () => [...items].filter((i) => i.book && !i.saved);
  function refresh() {
    const count = pending().length;
    const ready = saved();
    hint.textContent = ready
      ? ready +
        " " +
        (ready === 1 ? "book is" : "books are") +
        " in your private library."
      : "Read on any signed-in device. Only the text, chapter details and cover go to your account.";
    send.hidden = !count && !ready;
    send.textContent = count
      ? "Upload " + count + (count === 1 ? " book" : " books")
      : "View library";
    cancel.textContent = ready ? "Close" : "Cancel";
    choose.textContent = items.size ? "Choose more EPUBs" : "Choose EPUB files";
    choose.hidden = !!ready && !count;
    for (const button of dlg.querySelectorAll("button")) button.disabled = busy;
  }
  function close() {
    if (busy) return;
    dlg.close();
    list.replaceChildren();
    picker.value = "";
    if (saved()) library();
    items.clear();
  }
  choose.onclick = () => picker.click();
  cancel.onclick = close;
  dlg.oncancel = (e) => {
    e.preventDefault();
    close();
  };
  picker.onchange = async () => {
    const files = Array.from(picker.files ?? []);
    picker.value = "";
    busy = true;
    for (const file of files) {
      const row = document.createElement("li");
      const info = document.createElement("div");
      const title = document.createElement("strong");
      const status = document.createElement("small");
      const remove = document.createElement("button");
      const item: Item = { row, status };
      items.add(item);
      title.textContent = file.name;
      status.textContent = "Checking book…";
      remove.textContent = "×";
      remove.setAttribute("aria-label", "Remove " + file.name);
      remove.onclick = () => {
        items.delete(item);
        row.remove();
        refresh();
      };
      info.append(title, status);
      row.append(info, remove);
      list.append(row);
      refresh();
      try {
        const book = await prepare(file);
        title.textContent = book.title;
        const cover = document.createElement("canvas");
        cover.width = 84;
        cover.height = 124;
        const jpg = Uint8Array.from(atob(book.cover), (c) => c.charCodeAt(0));
        const bitmap = await createImageBitmap(
          new Blob([jpg], { type: "image/jpeg" }),
          { resizeWidth: 84, resizeHeight: 124 },
        );
        cover.getContext("2d")?.drawImage(bitmap, 0, 0, 84, 124);
        bitmap.close();
        row.prepend(cover);
        if (
          [...items].some(
            (i) => i.book && JSON.stringify(i.book) === JSON.stringify(book),
          )
        ) {
          status.textContent = "Already selected";
        } else {
          item.book = book;
          status.textContent = [book.author, book.chapters.length + " sections"]
            .filter(Boolean)
            .join(" · ");
        }
      } catch (err) {
        row.className = "error";
        status.textContent =
          err instanceof Error &&
          /^(Choose|Missing|Encrypted|Book|Cover|A JPEG|No readable|Couldn’t)/.test(
            err.message,
          )
            ? err.message
            : "Couldn’t open this EPUB";
      }
    }
    busy = false;
    refresh();
  };
  send.onclick = async () => {
    const queue = pending();
    if (!queue.length) return close();
    busy = true;
    refresh();
    for (const [n, item] of queue.entries()) {
      send.textContent = "Uploading " + (n + 1) + " of " + queue.length + "…";
      item.status.textContent = "Uploading…";
      item.row.className = "";
      try {
        await upload(account, item.book!);
        item.saved = true;
        item.row.querySelector("button")!.remove();
        item.status.textContent = "✓ In your library";
      } catch (err) {
        item.status.textContent =
          err instanceof TypeError
            ? "Check your connection and retry"
            : (err as Error).message;
        item.row.className = "error";
      }
    }
    busy = false;
    refresh();
    send.focus();
  };
  refresh();
  dlg.showModal();
}
