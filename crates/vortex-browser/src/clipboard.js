// Runs in the page's own world, before its scripts. A browser without a
// window has a clipboard of its own, which nothing else reads, so what the
// page copies is handed to Vortex, which has the system's.
(() => {
  const send = globalThis.vortexCopied;
  if (typeof send !== 'function') return;
  delete globalThis.vortexCopied;

  // As in a browser with a window: only what the user just did may write.
  const allowed = () => navigator.userActivation?.isActive === true;
  const refuse = () => {
    throw new DOMException('Write permission denied.', 'NotAllowedError');
  };

  const clipboard = globalThis.Clipboard?.prototype;
  if (clipboard) {
    clipboard.writeText = async function writeText(text) {
      const copied = String(text);
      if (!allowed()) refuse();
      send(copied);
    };
    clipboard.write = async function write(items) {
      if (!allowed()) refuse();
      for (const item of items) {
        if (item.types.includes('text/plain')) {
          const text = await item.getType('text/plain');
          send(await text.text());
          return;
        }
      }
      throw new DOMException('Only text can be copied here.', 'NotAllowedError');
    };
  }

  const selected = () => {
    const field = document.activeElement;
    return field && typeof field.selectionStart === 'number'
      ? field.value.slice(field.selectionStart, field.selectionEnd)
      : String(getSelection());
  };
  const { execCommand } = Document.prototype;
  const { setData } = DataTransfer.prototype;
  Document.prototype.execCommand = function (command, ...rest) {
    if (!/^(copy|cut)$/i.test(String(command))) return execCommand.call(this, command, ...rest);
    let copied = selected();
    // A page may put something else there than what is selected.
    DataTransfer.prototype.setData = function (type, data) {
      if (/^text(\/plain)?$/i.test(String(type))) copied = String(data);
      return setData.call(this, type, data);
    };
    try {
      const done = execCommand.call(this, command, ...rest);
      if (done && copied) send(copied);
      return done;
    } finally {
      DataTransfer.prototype.setData = setData;
    }
  };
})();
