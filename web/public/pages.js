// The lists of the details sheet: the session's subagents, its processes and
// terminals, and the repository's commits.

import { button, fillMeta, icon, make } from './views.js';

/** @typedef {import('./state.js').Entry} Entry */
/** @typedef {{ id: string, subject: string, author: string, date: string, refs?: string[] }} CommitInfo */
/** @typedef {import('./state.js').ProcessRow} ProcessRow */

/**
 * The subagents a Vortex that sends no list of them has in its rows, newest first,
 * each a button: a dot in what it is doing (orange running, grey done, red failed) and its task.
 * @param {Entry[] | undefined} entries
 * @param {(entry: Entry) => void} open
 */
export function subagentList(entries, open) {
  const list = make('div', 'pick-list');
  for (const entry of [...(entries ?? [])].reverse()) {
    if (entry.kind !== 'subagent') continue;
    const row = button('pick', '');
    row.dataset.status = entry.status ?? 'ok';
    row.setAttribute('aria-label', `${entry.text}, ${{ pending: 'running', ok: 'done', error: 'failed' }[entry.status ?? 'ok']}`);
    row.append(make('span', 'dot'), make('span', 'what', entry.text.replace(/^Agent: /, '')), icon('chevron-right'));
    row.addEventListener('click', () => open(entry));
    list.append(row);
  }
  return list;
}

/** How far in a row stands under the one it belongs to, and no further, so a deep tree keeps its words. */
const DEEPEST = 4;

/**
 * Every subagent, each under the one that started it: its task, how it is
 * doing in words, and a way to stop it while it runs.
 * @param {import('./state.js').AgentRow[]} agents
 * @param {{ open: (agent: import('./state.js').AgentRow) => void, stop: (agent: import('./state.js').AgentRow) => void }} actions
 */
export function agentList(agents, actions) {
  const list = make('ul', 'pick-list agents');
  for (const agent of agents) {
    const item = make('li', 'pick-row');
    item.style.setProperty('--depth', String(Math.min(agent.depth, DEEPEST)));
    const row = button('pick', '');
    row.dataset.status = agent.status;
    const text = make('span', 'what');
    text.append(make('span', 'subject', agent.name), make('span', 'meta', agent.says));
    row.append(make('span', 'dot'), text, icon('chevron-right'));
    row.addEventListener('click', () => actions.open(agent));
    item.append(row);
    if (agent.stops) item.append(stopButton(agent.name, () => actions.stop(agent)));
    list.append(item);
  }
  return list;
}

/** @param {string} what @param {() => void} stop */
function stopButton(what, stop) {
  const element = button('icon-button stop-one', '');
  element.setAttribute('aria-label', `Stop ${what}`);
  element.append(icon('square'));
  element.addEventListener('click', stop);
  return element;
}

/**
 * The agent's terminals, each with how it is doing and its last lines. The
 * elements stay while the lines change, so what is read is not scrolled away.
 */
export class TerminalList {
  /** @param {(terminal: import('./state.js').TerminalRow) => void} stop */
  constructor(stop) {
    this.stop = stop;
    this.element = make('div', 'terminals');
    /** @type {Map<number, { box: HTMLElement, name: HTMLElement, says: HTMLElement, lines: HTMLElement, stop: HTMLElement, terminal: import('./state.js').TerminalRow }>} */
    this.boxes = new Map();
  }

  /** @param {import('./state.js').TerminalRow[]} terminals */
  update(terminals) {
    const there = new Set(terminals.map((terminal) => terminal.number));
    for (const [number, kept] of this.boxes) {
      if (there.has(number)) continue;
      kept.box.remove();
      this.boxes.delete(number);
    }
    for (const terminal of terminals) {
      const kept = this.boxes.get(terminal.number) ?? this.add(terminal);
      kept.terminal = terminal;
      kept.box.dataset.status = terminal.status ?? 'idle';
      kept.name.textContent = terminal.name;
      kept.says.textContent = terminal.says;
      kept.stop.hidden = terminal.status !== 'pending';
      if (kept.lines.textContent === terminal.lines) continue;
      const { scrollHeight, scrollTop, clientHeight } = kept.lines;
      const atEnd = scrollHeight - scrollTop - clientHeight < 24;
      kept.lines.textContent = terminal.lines;
      kept.lines.hidden = terminal.lines.trim() === '';
      if (atEnd) kept.lines.scrollTop = kept.lines.scrollHeight;
    }
  }

  /** @param {import('./state.js').TerminalRow} terminal */
  add(terminal) {
    const box = make('section', 'terminal');
    const head = make('div', 'terminal-head');
    const text = make('span', 'what');
    const name = make('span', 'name');
    const says = make('span', 'meta');
    text.append(name, says);
    const lines = make('pre', 'detail');
    lines.tabIndex = 0;
    const kept = { box, name, says, lines, terminal, stop: stopButton(terminal.name, () => this.stop(kept.terminal)) };
    head.append(make('span', 'dot'), text, kept.stop);
    box.append(head, lines);
    this.element.append(box);
    this.boxes.set(terminal.number, kept);
    return kept;
  }
}

/**
 * The commits, newest first: the short id and the subject, then who and when.
 * @param {CommitInfo[]} commits
 * @param {(commit: CommitInfo) => void} open
 */
export function commitList(commits, open) {
  const list = make('div', 'pick-list');
  for (const commit of commits) {
    const row = button('pick commit', '');
    row.setAttribute('aria-label', `${commit.subject}, ${commit.author}, ${commit.date}`);
    const text = make('span', 'what');
    text.append(make('span', 'subject', commit.subject));
    const meta = make('span', 'meta');
    meta.append(make('code', undefined, commit.id.slice(0, 7)));
    for (const name of commit.refs ?? []) meta.append(make('span', 'ref', name));
    meta.append(make('span', undefined, `${commit.author}, ${commit.date}`));
    text.append(meta);
    row.append(text, icon('chevron-right'));
    row.addEventListener('click', () => open(commit));
    list.append(row);
  }
  return list;
}

/** The last folders of `path`, which say where it is; the whole path is shown when the row is opened. */
export function pathTail(/** @type {string} */ path) {
  const parts = path.split('/').filter(Boolean);
  return parts.length > 2 ? `…/${parts.slice(-2).join('/')}` : path;
}

/**
 * The processes as the desktop's page lists them, each under the one that
 * started it: the program and what it uses on a line, its command line
 * under it, then its pid, how long it has run and where. A tap shows the
 * command line and the folder whole.
 * @param {ProcessRow[]} processes
 * @param {number} more  processes left out
 */
export function processList(processes, more) {
  const list = make('ul', 'procs');
  for (const process of processes) {
    const row = make('li', 'proc');
    row.style.setProperty('--depth', String(Math.min(process.depth, DEEPEST)));
    const head = button('proc-head', '');
    head.setAttribute('aria-expanded', 'false');
    head.append(make('span', 'proc-name', process.name), make('span', 'proc-fig', process.cpu), make('span', 'proc-fig', process.memory));
    const command = make('code', 'proc-command', process.command);
    const facts = make('p', 'proc-facts');
    const parts = [`pid ${process.pid}`, process.up ? `up ${process.up}` : ''].filter(Boolean);
    fillMeta(facts, parts);
    if (process.cwd) {
      const where = make('span', 'proc-cwd');
      where.append(make('span', 'tail', pathTail(process.cwd)), make('span', 'whole', process.cwd));
      facts.append(' ', where);
    }
    head.addEventListener('click', () => {
      const open = row.classList.toggle('open');
      head.setAttribute('aria-expanded', String(open));
    });
    row.append(head, command, facts);
    list.append(row);
  }
  const box = make('div');
  box.append(list);
  if (more > 0) box.append(make('p', 'caption', `and ${more} more`));
  return box;
}
