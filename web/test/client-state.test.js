import assert from 'node:assert/strict';
import { test } from 'node:test';
import { goesOnAs, lastingId, chipWord, closingNote, prependEarlier, wantsEarlier, detailMeters, usageMeters, DRAFT_LIFE, draftOwner, forgetDrafts, readDraft, writeDraft, MAX_ENTRIES, pinnedHidesText, linkFacts, accountParts, mayWrite, dragCloses, elapsedWords, sheetSnap, turnClock, gather, homeState, linkNote, mayReconnect, pulled, mergeEntries, stampWords, meterParts, parseFragment, readPairingInput } from '../public/state.js';

/** @param {number} id @param {string} text @returns {import('../public/state.js').Entry} */
const entry = (id, text) => ({ id, kind: 'agent', text });

test('a changed entry replaces the old one in place and a new one is added', () => {
  const first = [entry(1, 'a'), entry(2, 'b')];
  const merged = mergeEntries(first, [entry(2, 'B'), entry(3, 'c')], false);
  assert.deepEqual(merged.map((e) => e.text), ['a', 'B', 'c']);
  assert.deepEqual(first.map((e) => e.text), ['a', 'b'], 'the old list is kept as it was');
});

test('the whole transcript replaces what was there, and only the last entries are kept', () => {
  assert.deepEqual(mergeEntries([entry(9, 'old')], [entry(1, 'new')], true), [entry(1, 'new')]);
  const many = Array.from({ length: MAX_ENTRIES + 5 }, (_, i) => entry(i, String(i)));
  const kept = mergeEntries([], many, true);
  assert.equal(kept.length, MAX_ENTRIES);
  assert.equal(kept[0].id, 5);
});

test('a pairing link is read, and one that is not ours is not', () => {
  const room = 'A'.repeat(22);
  const key = 'B'.repeat(43);
  assert.deepEqual(parseFragment(`#v=1&room=${room}&key=${key}`), { room, key });
  assert.equal(parseFragment(`#v=2&room=${room}&key=${key}`), null);
  assert.equal(parseFragment(`#v=1&room=${room}`), null);
  assert.equal(parseFragment(`#v=1&room=short&key=${key}`), null);
  assert.equal(parseFragment(''), null);
});

test('a transcript sent whole in parts is shown once all of it is there', () => {
  const row = (/** @type {number} */ id) => ({ id, kind: /** @type {const} */ ('agent'), text: String(id) });
  const incoming = new Map();
  assert.equal(gather(incoming, { session: 's', replace: true, more: true, entries: [row(1)] }), null, 'the first part alone is not shown');
  assert.equal(gather(incoming, { session: 's', replace: false, more: true, entries: [row(2)] }), null);
  assert.deepEqual(gather(incoming, { session: 's', replace: false, entries: [row(3)] }), { entries: [row(1), row(2), row(3)], replace: true });
  assert.deepEqual(gather(incoming, { session: 's', replace: false, entries: [row(4)] }), { entries: [row(4)], replace: false }, 'then rows come as they are');
  assert.deepEqual(gather(incoming, { session: 's', replace: true, entries: [row(5)] }), { entries: [row(5)], replace: true }, 'as an older Vortex sends it');
});

test('reconnecting is offered when the socket is closed, not while it is open or opening', () => {
  assert.equal(mayReconnect(undefined), true, 'never opened');
  assert.equal(mayReconnect(3), true, 'closed');
  assert.equal(mayReconnect(2), true, 'closing');
  assert.equal(mayReconnect(0), false, 'connecting');
  assert.equal(mayReconnect(1), false, 'open: Vortex is away, the relay is not');
});

test('the usage words mark their figures by how long each window is, or only give them for a narrow bar', () => {
  const meters = [
    { name: 'Current session', value: '42%', percent: 42 },
    { name: 'Weekly', value: '12%', percent: 12 },
  ];
  assert.deepEqual(meterParts(meters), ['5h 42%', '7d 12%']);
  assert.deepEqual(meterParts(meters, true), ['42%', '12%']);
  assert.deepEqual(meterParts([]), ['Usage']);
});

/** The refusal for `text`, or an empty string if it was read. */
const errorOf = (/** @type {string} */ text, /** @type {string} */ origin) => {
  const read = readPairingInput(text, origin);
  return 'error' in read ? read.error : '';
};

test('a pasted or scanned pairing is read from a link or its fragment, and from no other relay', () => {
  const room = 'A'.repeat(22);
  const key = 'B'.repeat(43);
  const fragment = `v=1&room=${room}&key=${key}`;
  const origin = 'https://relay.example.workers.dev';
  const pairing = { room, key };
  assert.deepEqual(readPairingInput(`  ${origin}/#${fragment}\n`, origin), pairing);
  assert.deepEqual(readPairingInput(`#${fragment}`, origin), pairing);
  assert.deepEqual(readPairingInput(fragment, origin), pairing);
  assert.deepEqual(readPairingInput(`/x#${fragment}`, origin), pairing);
  assert.match(errorOf(`https://other.example/#${fragment}`, origin), /another relay/);
  assert.match(errorOf('https://', origin), /not a link/);
  assert.match(errorOf('hello', origin), /not a pairing link/);
  assert.match(errorOf('   ', origin), /Paste/);
  // The secret is not echoed back in what the person is told.
  assert.ok(!JSON.stringify(readPairingInput(`https://other.example/#${fragment}`, origin)).includes(key));
});

test('a sheet pulled down closes past a third of its height, or on a quick flick, and not for a small pull', () => {
  assert.equal(dragCloses(0, 300, 2), false, 'not moved');
  assert.equal(dragCloses(40, 300, 0.1), false, 'a small slow pull springs back');
  assert.equal(dragCloses(101, 300, 0), true, 'past a third');
  assert.equal(dragCloses(40, 300, 0.8), true, 'a quick flick');
  assert.equal(dragCloses(10, 300, 2), false, 'too short to mean it');
});

test('a sheet with two heights goes to the one the finger let go nearer to, and a flick counts', () => {
  assert.equal(sheetSnap('mid', 300, 0, 300, 700), 'mid', 'not moved');
  assert.equal(sheetSnap('mid', 600, 0, 300, 700), 'top', 'pulled up past the half way');
  assert.equal(sheetSnap('mid', 400, 0, 300, 700), 'mid', 'pulled up a little');
  assert.equal(sheetSnap('mid', 400, -1, 300, 700), 'top', 'a quick flick up');
  assert.equal(sheetSnap('mid', 190, 0, 300, 700), 'close', 'pulled down past a third of the middle');
  assert.equal(sheetSnap('mid', 280, 0, 300, 700), 'mid', 'a small pull down springs back');
  assert.equal(sheetSnap('top', 650, 0.9, 300, 700), 'mid', 'a flick down from the top lands on the middle');
  assert.equal(sheetSnap('top', 650, 0, 300, 700), 'top', 'a short slow pull stays at the top');
  assert.equal(sheetSnap('top', 450, 0, 300, 700), 'mid', 'let go nearer the middle');
  assert.equal(sheetSnap('top', 250, 2, 300, 700), 'mid', 'from the top a flick never closes by itself');
  assert.equal(sheetSnap('top', 150, 0, 300, 700), 'close', 'pulled well below the middle');
  assert.equal(sheetSnap('mid', 600, 0, 300, 300), 'mid', 'content that fits has no top');
});

test('a running turn is timed in whole seconds, and only as far as it can be believed', () => {
  assert.equal(elapsedWords(0), '0s');
  assert.equal(elapsedWords(4999), '4s', 'whole seconds, not 4.9s');
  assert.equal(elapsedWords(65_000), '1m 5s');
  assert.equal(elapsedWords(3_725_000), '1h 2m');
  assert.equal(elapsedWords(-3000), '0s', 'a negative time is none');
  const running = { running: true, started_at: 1_000_000 };
  assert.equal(turnClock(running, 1_072_000), '1m 12s');
  assert.equal(turnClock(running, 990_000), '0s', 'a phone clock behind Vortex\'s');
  assert.equal(turnClock(running, 1_000_000 + 25 * 3600 * 1000), '', 'a turn that old is a clock that disagrees');
  assert.equal(turnClock({ running: true }, 5), '', 'from a Vortex that does not say');
  assert.equal(turnClock({ running: false, started_at: 1 }, 5), '', 'nothing runs');
});

test('home is waiting, silent, unreachable, empty or full by what has been heard', () => {
  const base = { known: false, count: 0, unreachable: false, heard: false, waited: false };
  assert.equal(homeState(base), 'loading', 'just connected');
  assert.equal(homeState({ ...base, waited: true }), 'silent', 'the relay answers and Vortex does not');
  assert.equal(homeState({ ...base, heard: true, waited: true }), 'loading', 'Vortex spoke, the sessions are on their way');
  assert.equal(homeState({ ...base, unreachable: true, waited: true }), 'unreachable');
  assert.equal(homeState({ ...base, known: true }), 'empty', 'empty only once Vortex has said so');
  assert.equal(homeState({ ...base, known: true, count: 2, unreachable: true }), 'full', 'what was known stays while offline');
});

test('the way to Vortex is told in one line, and only a good one is silent', () => {
  const open = { paired: true, readyState: 1, heard: false, waited: false };
  assert.equal(linkNote({ ...open, paired: false }).phase, 'unpaired');
  assert.equal(linkNote({ ...open, readyState: undefined }).phase, 'connecting');
  assert.equal(linkNote({ ...open, readyState: 0 }).phase, 'connecting');
  assert.deepEqual(linkNote({ ...open, readyState: 3 }), { phase: 'offline', text: 'Offline, retrying', retry: true });
  assert.equal(linkNote(open).phase, 'waiting');
  assert.equal(linkNote({ ...open, away: true }).phase, 'silent', 'the relay says so at once');
  assert.equal(linkNote({ ...open, waited: true }).phase, 'silent');
  assert.equal(linkNote({ ...open, heard: true, waited: true }).phase, 'online');
  assert.equal(linkNote({ ...open, readyState: 3, heard: true }).retry, true, 'a lost connection is offline however it was before');
});

test('a pull moves the page half as far as the finger, to a limit, and refreshes only from far enough', () => {
  assert.deepEqual(pulled(-20), { offset: 0, armed: false });
  assert.deepEqual(pulled(60), { offset: 30, armed: false });
  assert.deepEqual(pulled(112), { offset: 56, armed: true });
  assert.deepEqual(pulled(1000), { offset: 88, armed: true }, 'held back at the limit');
});

test('an account says it is the usual sign-in before its plan', () => {
  assert.deepEqual(accountParts({ id: '', name: 'me@example.com', usual: true, detail: 'Max' }), ['Default sign-in', 'Max']);
  assert.deepEqual(accountParts({ id: 'a1', name: 'you@example.com', detail: 'Pro' }), ['Pro']);
  assert.deepEqual(accountParts({ id: '', name: 'Default Codex sign-in', usual: true }), ['Default sign-in']);
});

test('a message is not sent while a usage limit stops it', () => {
  const ready = { sending: false, limit: '', text: 'hi', files: 0 };
  assert.equal(mayWrite(ready), true);
  assert.equal(mayWrite({ ...ready, limit: 'Usage limit reached, resets 15:00' }), false);
  assert.equal(mayWrite({ ...ready, limit: undefined }), true, 'a Vortex that does not say');
  assert.equal(mayWrite({ ...ready, text: '  ' }), false);
  assert.equal(mayWrite({ ...ready, text: '', files: 1 }), true);
  assert.equal(mayWrite({ ...ready, sending: true }), false);
});

test('the settings tell whether the relay answers and whether Vortex is heard', () => {
  assert.deepEqual(linkFacts({ now: 20000, lastPong: 17000, read: 12, unreadable: 1 }), { relay: 'Answered 3s ago', frames: '12 read, 1 unreadable' });
  assert.equal(linkFacts({ now: 20000, lastPong: 0, read: 0, unreadable: 0 }).relay, 'Not heard yet');
});

test('the pinned message offers more only when its line leaves something out', () => {
  assert.equal(pinnedHidesText('Fix the build', false), false);
  assert.equal(pinnedHidesText('Fix the build\n\n  \n', false), false, 'blank lines hide nothing');
  assert.equal(pinnedHidesText('Fix the build\nand the tests', false), true);
  assert.equal(pinnedHidesText('A line the width cut off', true), true);
});

/** @returns {import('../public/state.js').KeyStore} */
function fakeStore() {
  const map = new Map();
  return {
    getItem: (key) => map.get(key) ?? null,
    setItem: (key, value) => void map.set(key, value),
    removeItem: (key) => void map.delete(key),
    key: (index) => Array.from(map.keys())[index] ?? null,
    get length() {
      return map.size;
    },
  };
}

test('each session keeps its own unsent message, and sending or emptying the field drops it', () => {
  const store = fakeStore();
  writeDraft(store, 'a', 'o', 'half a thought');
  writeDraft(store, 'b', 'o', 'another');
  assert.equal(readDraft(store, 'a', 'o'), 'half a thought');
  assert.equal(readDraft(store, 'b', 'o'), 'another');
  assert.equal(readDraft(store, 'c', 'o'), '');
  writeDraft(store, 'a', 'o', '');
  assert.equal(readDraft(store, 'a', 'o'), '');
  assert.equal(store.length, 1);
});

test('a draft nobody came back to expires, and unpairing forgets them all', () => {
  const store = fakeStore();
  store.setItem('unrelated', 'kept');
  writeDraft(store, 'old', 'o', 'x', 1000);
  writeDraft(store, 'new', 'o', 'y', 1000 + DRAFT_LIFE);
  assert.equal(readDraft(store, 'old', 'o', 1000 + DRAFT_LIFE), '');
  forgetDrafts(store, 1000 + DRAFT_LIFE + 1);
  assert.equal(store.length, 2, 'only the expired draft goes');
  forgetDrafts(store);
  assert.equal(store.getItem('unrelated'), 'kept');
  assert.equal(store.length, 1);
});

test('a session is known again by its conversation once Vortex starts again', () => {
  const store = fakeStore();
  const before = { id: 'c1-7', conversation: 'k1', project: 'kiln', harness: 'Claude Code', title: 'Fix', status: /** @type {const} */ ('idle') };
  const after = { ...before, id: 'c2-3', title: 'Fix the build' };
  const other = { ...before, conversation: 'k2' };
  writeDraft(store, lastingId(before), draftOwner(before), 'half a thought');
  assert.equal(readDraft(store, lastingId(after), draftOwner(after)), 'half a thought');
  assert.equal(readDraft(store, lastingId(other), draftOwner(other)), '');
  assert.equal(goesOnAs([other, after], before.conversation), after);
  assert.equal(goesOnAs([other, after], undefined), undefined, 'nothing was said in it');
});

test('a damaged draft reads as none', () => {
  const store = fakeStore();
  store.setItem('vortex-remote-draft:s', '{not json');
  assert.equal(readDraft(store, 's', 'o'), '');
});

test('after Vortex restarts, a draft is not given to a different chat that got the same id', () => {
  const store = fakeStore();
  const before = { id: 'c7', project: 'kiln', harness: 'Claude Code', title: 'Fix the build' };
  writeDraft(store, before.id, draftOwner(before), 'rm -rf it');
  assert.equal(readDraft(store, 'c7', draftOwner(before)), 'rm -rf it');
  assert.equal(readDraft(store, 'c7', draftOwner({ ...before, title: 'Write the docs' })), '');
  assert.equal(readDraft(store, 'c7', draftOwner({ ...before, project: 'other' })), '');
});

test('the subagents, processes and repository are told apart from the usage', () => {
  const named = (/** @type {string} */ name) => ({ name, value: '' });
  const meters = ['Current session', 'Subagents', 'Context window', 'Git', 'Resources'].map(named);
  assert.deepEqual(usageMeters(meters).map((meter) => meter.name), ['Current session', 'Context window']);
  assert.deepEqual(detailMeters(meters).map((meter) => meter.name), ['Subagents', 'Git', 'Resources']);
  assert.deepEqual(detailMeters(undefined), []);
});

test('rows older than the kept ones go in front, and none is added twice', () => {
  const have = [entry(10, 'j'), entry(11, 'k')];
  const joined = prependEarlier(have, [entry(8, 'h'), entry(9, 'i'), entry(10, 'again')]);
  assert.deepEqual(joined.map((e) => e.id), [8, 9, 10, 11]);
  assert.equal(joined[2].text, 'j', 'the row kept stays as it was');
  const many = Array.from({ length: MAX_ENTRIES + 5 }, (_, i) => entry(i, String(i)));
  assert.equal(mergeEntries([], many, true, MAX_ENTRIES + 200).length, MAX_ENTRIES + 5, 'earlier rows loaded are not dropped');
});

test('earlier rows are asked for at the top of a full view, once, until the first row is in hand', () => {
  const top = { scrollTop: 0, kept: 500, keep: 500, exhausted: false, asking: false };
  assert.equal(wantsEarlier(top), true);
  assert.equal(wantsEarlier({ ...top, kept: 120 }), false, 'a short chat has nothing older');
  assert.equal(wantsEarlier({ ...top, scrollTop: 900 }), false);
  assert.equal(wantsEarlier({ ...top, asking: true }), false);
  assert.equal(wantsEarlier({ ...top, exhausted: true }), false);
  assert.equal(wantsEarlier({ ...top, kept: 700, keep: 700 }), true, 'after a page it may ask for the next');
});

test('a message is stamped with its time, and its day when that is not today', () => {
  const where = { locale: 'en-GB', timeZone: 'UTC' };
  const now = Date.UTC(2026, 11, 7, 12, 0);
  assert.equal(stampWords(Date.UTC(2026, 11, 7, 9, 5), now, where), '09:05');
  assert.equal(stampWords(Date.UTC(2026, 11, 6, 23, 59), now, where), '6 Dec 23:59');
});

test('the chips at the end say a detail meter in a few words', () => {
  assert.equal(chipWord({ name: 'Subagents', value: '1 running of 3' }), '1/3');
  assert.equal(chipWord({ name: 'Resources', value: '12% CPU, 320.0 MB', notes: ['2 processes'] }), '2');
  assert.equal(chipWord({ name: 'Resources', value: '12% CPU, 320.0 MB' }), '12% CPU, 320.0 MB');
  assert.equal(chipWord({ name: 'Git', value: 'main' }), 'main');
});

test('closing a session says what it ends', () => {
  assert.match(closingNote({ status: 'running' }), /^It is still at work: this stops its agent/);
  assert.match(closingNote({ status: 'asking' }), /still at work/);
  assert.doesNotMatch(closingNote({ status: 'idle' }), /at work/);
});
