import assert from 'node:assert/strict';
import { test } from 'node:test';
import { NOTIFY_NOTES, answerOf, groupByProject, mayInterrupt, meterParts, meterSummary, newSessionIn, notifyStatus, readKinds, shown } from '../public/state.js';

const session = (id, status = 'idle') => ({ id, title: id, project: 'p', status });
const controls = {
  session: 'c1',
  model: 'opus',
  effort: 'high',
  mode: 'default',
  models: [
    { id: 'opus', name: 'Opus', efforts: [{ id: 'high', name: 'High' }, { id: 'max', name: 'Max' }] },
    { id: 'haiku', name: 'Haiku', efforts: [] },
    { id: 'sonnet', name: 'Sonnet', efforts: [{ id: 'low', name: 'Low' }] },
  ],
};

test('sessions are grouped by project, those waiting for the person first', () => {
  const of = (id, project, status = 'idle') => ({ ...session(id, status), project });
  const groups = groupByProject([of('a', 'x'), of('b', 'y'), of('c', 'x', 'asking'), of('d', 'x')]);
  assert.deepEqual(groups.map((g) => [g.project, g.sessions.map((s) => s.id)]), [['x', ['c', 'a', 'd']], ['y', ['b']]]);
  assert.deepEqual(groupByProject([]), []);
});

test('a choice shows at once and gives way to what Vortex confirms', () => {
  assert.equal(shown(controls, {}).model, 'opus');
  assert.equal(shown(controls, { mode: 'plan' }).mode, 'plan');
  assert.equal(shown({ ...controls, mode: 'plan' }, {}).mode, 'plan');
});

test('another model takes only an effort it offers', () => {
  assert.equal(shown(controls, { model: 'sonnet' }).effort, 'low');
  assert.equal(shown(controls, { model: 'haiku' }).effort, 'high', 'a model with no efforts keeps the shown one');
  assert.equal(shown(controls, { effort: 'max' }).effort, 'max');
});

test('a new session is the first id that was not there before', () => {
  const before = new Set(['a', 'b']);
  assert.equal(newSessionIn(before, [session('a'), session('b')]), null);
  assert.equal(newSessionIn(before, [session('a'), session('n'), session('b')]), 'n');
});

test('answers are the own words, else the chosen options in the order offered', () => {
  const question = { header: 'h', text: 't', multi_select: true, options: [
    { id: 'Red', name: 'Red' }, { id: 'Green', name: 'Green' }, { id: 'Blue', name: 'Blue' }] };
  assert.equal(answerOf(question, new Set(['Blue', 'Red']), ''), 'Red, Blue');
  assert.equal(answerOf(question, new Set(['Blue']), '  teal '), 'teal');
  assert.equal(answerOf(question, new Set(), ''), '', 'nothing chosen is no answer');
});

test('a request waits as a banner while a sheet is open', () => {
  assert.equal(mayInterrupt(null), true);
  assert.equal(mayInterrupt('settings-sheet'), false);
});

test('the notifications switch says why it cannot be turned on', () => {
  const browser = { supported: true, installed: false, ios: false, permission: 'default', subscribed: false };
  assert.equal(notifyStatus(browser), 'off');
  assert.equal(notifyStatus({ ...browser, permission: 'granted', subscribed: true }), 'on');
  assert.equal(notifyStatus({ ...browser, permission: 'granted' }), 'off', 'allowed but not subscribed');
  assert.equal(notifyStatus({ ...browser, permission: 'denied' }), 'denied');
  assert.equal(notifyStatus({ ...browser, supported: false }), 'unsupported');
  assert.equal(notifyStatus({ ...browser, supported: false, ios: true }), 'install', 'an iPhone in a tab');
  assert.equal(notifyStatus({ ...browser, supported: false, ios: true, installed: true }), 'unsupported');
  for (const note of Object.values(NOTIFY_NOTES)) assert.ok(note.length > 20);
});

test('both kinds are wanted until the person says otherwise', () => {
  assert.deepEqual(readKinds(null), { ask: true, done: true });
  assert.deepEqual(readKinds('{"done":false}'), { ask: true, done: false });
  assert.deepEqual(readKinds('not json'), { ask: true, done: true });
});

test('the usage chip names the session and the long window, the two kept in sight', () => {
  assert.deepEqual(meterParts(undefined), ['Usage']);
  assert.deepEqual(meterParts([{ name: 'Tokens spent', value: '6.3k' }]), ['Usage']);
  assert.deepEqual(meterParts([{ name: 'Context window', value: '50k of 200k', percent: 25 }]), ['Usage'], 'the context has its own chip');
  const both = [{ name: 'Current session', value: '0% used', percent: 0 }, { name: 'Weekly', value: '', percent: 12 }];
  assert.deepEqual(meterParts(both), ['Session 0%', 'Weekly 12%']);
  assert.equal(meterSummary(both), 'Session 0%, Weekly 12%');
});
