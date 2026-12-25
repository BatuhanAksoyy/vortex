import assert from 'node:assert/strict';
import { test } from 'node:test';
import { NOTIFY_NOTES, answerOf, askToShow, completeCommand, groupByProject, matchCommands, phoneCommand, typedCommand, mayInterrupt, meterParts, meterSummary, newSessionIn, notifyStatus, readKinds, shown, limitMeters, meterName, meterNotes, stampWords, waitOffer, waitWords } from '../public/state.js';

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

test('an open request stays until it is answered, then the oldest one waiting shows', () => {
  const ask = (session, request) => ({ session, request, title: '', detail: '' });
  const [first, second] = [ask('a', '1'), ask('b', '2')];
  const asks = new Map([['a', first], ['b', second]]);
  assert.equal(askToShow(asks, first, true, second), first, 'its sheet is open');
  assert.equal(askToShow(asks, first, false, second), second, 'put aside, it gives way to a new one');
  assert.equal(askToShow(asks, first, false), first, 'and to nothing else');
  asks.delete('b');
  assert.equal(askToShow(asks, second, true), first, 'answered');
  const next = ask('a', '3');
  asks.set('a', next);
  assert.equal(askToShow(asks, first, true, next), next, 'the session asks something else now');
  assert.equal(askToShow(new Map(), first, true), null);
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

test('the usage chip writes the session and the long window by their lengths, the two kept in sight', () => {
  assert.deepEqual(meterParts(undefined), ['Usage']);
  assert.deepEqual(meterParts([{ name: 'Tokens spent', value: '6.3k' }]), ['Usage']);
  assert.deepEqual(meterParts([{ name: 'Context window', value: '50k of 200k', percent: 25 }]), ['Usage'], 'the context has its own chip');
  const both = [{ name: 'Current session', value: '0% used', percent: 0 }, { name: 'Weekly', value: '', percent: 12 }];
  assert.deepEqual(meterParts(both), ['5h 0%', '7d 12%']);
  assert.equal(meterSummary(both), '5-hour limit 0%, Weekly limit 12%', 'a screen reader hears the names');
  const monthly = [{ name: 'Monthly', value: '', percent: 3 }];
  assert.deepEqual(meterParts(monthly), ['30d 3%']);
  assert.equal(meterSummary(monthly), 'Monthly limit 3%');
  assert.deepEqual(meterParts([{ name: 'Long', value: '', percent: 3 }]), ['Long 3%'], 'a window of no known length keeps its name');
  const fortnight = [{ name: 'Long', title: '14-day limit', value: '', percent: 3 }];
  assert.deepEqual(meterParts(fortnight), ['14d 3%']);
  assert.equal(meterSummary(fortnight), '14-day limit 3%');
});

test('a command name is typed only in the first word, as on the desktop', () => {
  assert.equal(typedCommand('/go', 3), 'go');
  assert.equal(typedCommand('/go', 2), 'g');
  assert.equal(typedCommand('/', 1), '');
  assert.equal(typedCommand('/goal ship it', 13), undefined);
  assert.equal(typedCommand('hi /go', 6), undefined);
  assert.equal(typedCommand('', 0), undefined);
});

test('commands match as the desktop ranks them, in any case', () => {
  const commands = [
    { name: 'context' },
    { name: 'code-review', aliases: ['review'] },
    { name: 'antigravity:review' },
    { name: 'compact' },
    { name: 'clear', aliases: ['reset', 'new'] },
    { name: 'goal' },
  ];
  const names = (/** @type {{ name: string }[]} */ found) => found.map((one) => one.name);
  assert.deepEqual(names(matchCommands(commands, 'review')), ['code-review', 'antigravity:review']);
  assert.deepEqual(names(matchCommands(commands, 'co')), ['code-review', 'compact', 'context']);
  assert.deepEqual(names(matchCommands(commands, 'RES')), ['clear']);
  assert.deepEqual(names(matchCommands(commands, 'Goal')), ['goal'], 'a keyboard that capitalises still finds it');
  assert.equal(matchCommands(commands, '').length, commands.length);
  assert.deepEqual(matchCommands(commands, 'zzz'), []);
});

test('picking a command writes its name as offered and keeps what follows', () => {
  assert.deepEqual(completeCommand('/Go', 'goal'), { text: '/goal ', cursor: 6 });
  assert.deepEqual(completeCommand('/go ship it', 'goal'), { text: '/goal ship it', cursor: 6 });
});

test('the phone answers the usage, the context and the model list with its own sheets', () => {
  assert.equal(phoneCommand('/usage'), 'usage');
  assert.equal(phoneCommand(' /cost '), 'usage');
  assert.equal(phoneCommand('/stats'), 'usage');
  assert.equal(phoneCommand('/context'), 'context');
  assert.equal(phoneCommand('/Usage'), 'usage', 'a keyboard that capitalises still opens it');
  assert.equal(phoneCommand('/model'), 'model');
  assert.equal(phoneCommand('/model sonnet'), undefined, 'a model named goes to Vortex');
  assert.equal(phoneCommand('/clear'), undefined);
  assert.equal(phoneCommand('/goal ship it'), undefined);
  assert.equal(phoneCommand('usage'), undefined);
});

test('a limit counts down to its reset, and keeps the line of a Vortex that does not say when', () => {
  const now = 1_000_000;
  const minutes = (/** @type {number} */ count) => count * 60_000;
  const meter = { name: 'Current session', value: '92% used', percent: 92, notes: ['Resets 19:19'] };
  assert.deepEqual(meterNotes(meter, now), ['Resets 19:19']);
  assert.deepEqual(meterNotes({ ...meter, resets_at: now + minutes(138) }, now), ['Resets in 2h 18m (19:19)']);
  assert.equal(waitWords(minutes(48)), '48m');
  assert.equal(waitWords(minutes(76 * 60)), '3d 4h');
  assert.equal(meterName(meter), '5-hour limit', 'from a Vortex that sends no title too');
  assert.deepEqual(limitMeters([meter, { name: 'Prompt cache', value: 'warm' }]), [meter]);
});

test('what is written may wait for the limit, else the turn it cut off', () => {
  const now = Date.now();
  const limited = { limit: 'Usage limit reached', limit_opens_at: now + 60_000 };
  const at = stampWords(limited.limit_opens_at, now);
  assert.equal(waitOffer(limited, true, now), `Send at ${at}`);
  assert.equal(waitOffer(limited, false, now), '');
  assert.equal(waitOffer({ ...limited, cut_off: true }, false, now), `Continue at ${at}`);
  assert.equal(waitOffer({ limit: 'Usage limit reached' }, true, now), '', 'an older Vortex takes no such message');
  assert.equal(waitOffer({ limit_opens_at: now }, true, now), '');
});
