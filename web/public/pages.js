// The lists that open pages: the session's subagents, and the repository's commits.

import { button, icon, make } from './views.js';

/** @typedef {import('./state.js').Entry} Entry */
/** @typedef {{ id: string, subject: string, author: string, date: string, refs?: string[] }} CommitInfo */

/**
 * The subagents the session has, newest first, each a button: a dot in what it is doing
 * (orange running, grey done, red failed) and its task.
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
