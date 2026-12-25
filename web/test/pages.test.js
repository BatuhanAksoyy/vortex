// What the phone's lists and pages say, apart from how they are drawn.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { parseInline, plainText } from '../public/md.js';
import { chipWord, fileKind, homeWords, linkNote, markOf, modeWarning, otherProjects, pushWords, quoteInto, withUsual } from '../public/state.js';

/** @param {string} id @param {Partial<import('../public/state.js').Session>} [more] @returns {import('../public/state.js').Session} */
const session = (id, more) => ({ id, title: id, project: 'app', status: 'idle', ...more });

test('a session says how it ended until it does something again', () => {
  assert.equal(markOf(session('a')), null, 'nothing to say of one that was looked at');
  assert.equal(markOf(session('a', { ended: 'done' }))?.kind, 'done');
  assert.equal(markOf(session('a', { ended: 'limited' }))?.name, 'Stopped at a usage limit');
  assert.equal(markOf(session('a', { ended: 'failed', status: 'running' }))?.kind, 'running');
  const kinds = /** @type {const} */ (['done', 'failed', 'limited', 'signed_out']);
  const icons = kinds.map((ended) => markOf(session('a', { ended }))?.icon);
  assert.equal(new Set(icons).size, kinds.length, 'told apart by more than their colour');
});

test('a recent project is offered once: with its sessions, or apart when it has none', () => {
  const project = (/** @type {string} */ id, /** @type {string} */ name) => ({ id, name, place: '~' });
  const projects = [project('1', 'app'), project('2', 'site'), project('3', 'app')];
  assert.deepEqual(otherProjects(projects, [session('a')]).map((one) => one.id), ['2', '3'], 'another folder of the same name stays');
  assert.equal(otherProjects(projects, []).length, 3);
});

test('home says why it is empty and what can be done', () => {
  assert.match(homeWords('empty', true), /Start one in a recent project/);
  assert.match(homeWords('empty', false), /Open one there/);
  assert.match(homeWords('unreachable', false), /^Not connected/);
  assert.equal(homeWords('loading', false), '');
  assert.equal(homeWords('full', true), '');
});

test('a try to connect again does not read as the first', () => {
  const facts = { paired: true, readyState: 0, heard: false, waited: false };
  assert.equal(linkNote(facts).text, 'Connecting');
  assert.equal(linkNote({ ...facts, lost: true }).text, 'Reconnecting');
});

test('the usual sign-in is always among the accounts, by its name once Vortex gives it', () => {
  assert.deepEqual(withUsual(undefined), [{ id: '', name: 'Default sign-in' }]);
  const named = [{ id: '', name: 'me@example.com' }, { id: 'b', name: 'Second' }];
  assert.equal(withUsual(named), named);
  assert.equal(withUsual([named[1]]).length, 2);
});

test('a mode the phone cannot choose is named, and said to be dangerous when it is', () => {
  const modes = [{ id: 'ask', name: 'Ask before edits' }];
  assert.equal(modeWarning({ session: 'a', mode: 'ask', mode_name: 'Ask before edits', modes }), '');
  assert.match(modeWarning({ session: 'a', mode: 'bypass', mode_name: 'Bypass permissions', unasked: true, modes }), /without asking/);
  assert.equal(modeWarning({ session: 'a', mode: 'x', modes }), '', 'an older Vortex does not name it');
});

test('a quotation goes under what was being written', () => {
  assert.equal(quoteInto('', 'one\n\ntwo'), '> one\n>\n> two\n\n');
  assert.equal(quoteInto('Look:\n', 'one'), 'Look:\n\n> one\n\n');
});

test('a message is copied as it reads, or as it was written', () => {
  const text = '# Plan\n\nRun `npm test` **now**.\n\n- one\n  - two\n\n```sh\nnpm test\n```';
  assert.equal(plainText(text), 'Plan\n\nRun npm test now.\n\n- one\n  - two\n\nnpm test');
});

test('a link to a file keeps its name, for Vortex to say whether it is one', () => {
  assert.deepEqual(parseInline('[plan](docs/plan.md)'), [{ t: 'named', name: 'docs/plan.md', c: [{ t: 'text', v: 'plan' }] }]);
  assert.deepEqual(parseInline('[plan](<my plan.md>)')[0], { t: 'named', name: '<my plan.md>', c: [{ t: 'text', v: 'plan' }] });
  assert.equal(fileKind('docs/PLAN.MD'), 'markdown');
  assert.equal(fileKind('src/a.js'), 'text');
});

test('the chips and the buttons count what there is', () => {
  assert.equal(chipWord({ name: 'Terminals', value: '1 running of 2' }), '1/2');
  assert.equal(pushWords({ ahead: 2 }), 'Push (2)');
  assert.equal(pushWords({}), 'Push', 'a branch that was never pushed');
});
