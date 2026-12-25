// What is not committed in the session's repository: the files, each opening
// what changed in it, and committing and pushing them. As with a permission,
// what changes something is asked once more before it is sent.

import { pushWords } from './state.js';
import { button, icon, make } from './views.js';

/** @typedef {import('./state.js').Changes} Changes */
/** @typedef {import('./state.js').ChangedFile} ChangedFile */

export class GitPage {
  /**
   * @param {{
   *   open: (path: string) => void,
   *   commit: (files: string[], message: string) => void,
   *   push: (sure: boolean) => void,
   * }} actions
   */
  constructor(actions) {
    this.actions = actions;
    /** @type {Changes | null} */
    this.changes = null;
    /** The files the user leaves out; a file that comes later is in, as in Vortex. @type {Set<string>} */
    this.left = new Set();
    /** What the next tap on its button does, after it was asked about. @type {'commit' | 'push' | null} */
    this.asking = null;
    this.busy = false;

    this.element = make('section', 'changes');
    this.head = make('h3', 'list-head');
    this.list = make('ul', 'pick-list');
    this.message = document.createElement('textarea');
    this.message.rows = 2;
    this.message.placeholder = 'Commit message';
    this.message.setAttribute('aria-label', 'Commit message');
    this.question = make('p', 'warning');
    this.question.setAttribute('role', 'status');
    this.pushes = button('', 'Push');
    this.commits = button('primary', 'Commit');
    const actionsRow = make('div', 'actions');
    actionsRow.append(this.pushes, this.commits);
    this.element.append(this.head, this.list, this.message, this.question, actionsRow);

    this.message.addEventListener('input', () => this.ask(null));
    this.commits.addEventListener('click', () => this.onCommit());
    this.pushes.addEventListener('click', () => this.onPush());
  }

  /** Forgets one session's repository, for another's. */
  clear() {
    this.changes = null;
    this.left.clear();
    this.message.value = '';
    this.busy = false;
    this.asking = null;
  }

  /** @param {Changes} changes */
  update(changes) {
    const branchChanged = this.changes !== null && this.changes.branch !== changes.branch;
    this.changes = changes;
    if (branchChanged) this.asking = null;
    this.list.replaceChildren(...changes.files.map((file) => this.row(file)));
    this.draw();
  }

  /** What was asked is done, or was refused; `kept` keeps the message to try again. */
  settle(/** @type {boolean} */ kept) {
    if (!this.busy) return;
    this.busy = false;
    if (!kept && this.sent === 'commit') this.message.value = '';
    this.draw();
  }

  /** @param {ChangedFile} file */
  row(file) {
    const item = make('li', 'pick-row');
    const tick = make('label', 'tick');
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.checked = !this.left.has(file.path);
    box.setAttribute('aria-label', `Commit ${file.path}`);
    box.addEventListener('change', () => {
      if (box.checked) this.left.delete(file.path);
      else this.left.add(file.path);
      this.ask(null);
    });
    tick.append(box);
    const row = button('pick', '');
    const counts = make('span', 'counts');
    if (file.added > 0) counts.append(make('span', 'add', `+${file.added}`));
    if (file.removed > 0) counts.append(make('span', 'del', `\u2212${file.removed}`));
    row.append(make('span', 'letter', file.letter), make('span', 'what path', file.path), counts, icon('chevron-right'));
    row.setAttribute('aria-label', `${file.path}${file.conflicted ? ', in conflict' : ''}, ${file.added} added, ${file.removed} removed: show the changes`);
    row.addEventListener('click', () => this.actions.open(file.path));
    item.append(tick, row);
    return item;
  }

  taken() {
    return (this.changes?.files ?? []).map((file) => file.path).filter((path) => !this.left.has(path));
  }

  /** @param {'commit' | 'push' | null} what */
  ask(what) {
    this.asking = what;
    this.draw();
  }

  onCommit() {
    if (this.asking !== 'commit') {
      this.ask('commit');
      return;
    }
    this.busy = true;
    this.sent = 'commit';
    this.asking = null;
    this.actions.commit(this.taken(), this.message.value.trim());
    this.draw();
  }

  onPush() {
    if (this.asking !== 'push') {
      this.ask('push');
      return;
    }
    this.busy = true;
    this.sent = 'push';
    this.asking = null;
    this.actions.push(this.changes?.protected === true);
    this.draw();
  }

  draw() {
    const { changes } = this;
    this.element.hidden = changes === null;
    if (!changes) return;
    const count = changes.files.length;
    const taken = this.taken().length;
    const files = taken === 1 ? '1 file' : `${taken} files`;
    // Where every file in it was committed, only a push may be left to do.
    const some = count > 0;
    const conflicted = changes.files.some((file) => file.conflicted);
    this.head.textContent = some ? 'Not committed' : 'Everything is committed.';
    this.message.hidden = !some;
    this.commits.hidden = !some;
    this.pushes.hidden = !changes.pushes;
    this.commits.textContent = this.asking === 'commit' ? 'Yes, commit' : `Commit ${files}`;
    this.pushes.textContent = this.asking === 'push' ? 'Yes, push' : pushWords(changes);
    const writable = this.message.value.trim() !== '' && taken > 0 && !conflicted;
    this.commits.disabled = this.busy || !writable;
    this.pushes.disabled = this.busy;
    this.question.textContent = this.words(files, conflicted);
    this.question.hidden = this.question.textContent === '';
  }

  /** @param {string} files @param {boolean} conflicted */
  words(files, conflicted) {
    const branch = this.changes?.branch || 'no branch';
    if (this.busy) return this.sent === 'push' ? 'Pushing' : 'Committing';
    if (this.asking === 'commit') return `Commit ${files} to ${branch}?`;
    if (this.asking === 'push') return this.changes?.protected ? `${branch} is a protected branch. Push to it?` : `Push ${branch}?`;
    if (conflicted) return 'Some files are in conflict. Resolve them in Vortex, on your computer.';
    return '';
  }
}
