import assert from 'node:assert/strict';
import { test } from 'node:test';
import { answerOf, mayInterrupt, newSessionIn, pickSession, shown } from '../public/state.js';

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

test('the app opens on the watched session, else the one that asks, else the first', () => {
  const all = [session('a'), session('b', 'asking'), session('c')];
  assert.equal(pickSession(all, 'c'), 'c');
  assert.equal(pickSession(all, 'gone'), 'b');
  assert.equal(pickSession([session('a'), session('c')], null), 'a');
  assert.equal(pickSession([], 'a'), null);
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
