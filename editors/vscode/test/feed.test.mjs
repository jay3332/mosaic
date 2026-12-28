// What a panel is told, and when: without the editor and without a server.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Feed } from '../src/feed.ts';

const at = (line, uri = 'file:///a/main.mos') => ({ uri, line, character: 0 });
const file = (path, text) => ({ path, uri: `file:///a/${path}`, text });
/** The rest of an answer. */
const program = (revision, component, files = [], more = { gone: [] }) => ({ revision, package: 'a', component, files, ...more });
/** Lets everything happen that waits for nothing else. */
const settled = () => new Promise(done => setImmediate(done));

/** A feed whose questions wait for `answer`. */
function begin() {
  const questions = [], told = [];
  const feed = new Feed(
    (spot, have) => new Promise((done, failed) => questions.push({ line: spot.line, have, done, failed })),
    message => told.push(message),
    ({ uri }) => `${uri} has nothing`,
  );
  /** Answers the only question that there is. */
  const answer = async what => {
    assert.equal(questions.length, 1);
    const question = questions.shift();
    if (what instanceof Error) question.failed(what);
    else question.done(what);
    await settled();
    return question;
  };
  return { feed, questions, told, answer };
}

test('one question at a time, and then the newest', async () => {
  const { feed, questions, told, answer } = begin();
  for (const line of [1, 2, 3]) feed.want(at(line));
  assert.deepEqual(questions.map(({ line }) => line), [1]);
  await answer(program(7, 'main.A', [file('main.mos', 'a'), file('b.mos', 'b')], {}));
  assert.deepEqual(questions.map(({ line, have }) => [line, have]), [[3, 7]]);
  // The first answer counts too: the second one only has what is different from it.
  assert.deepEqual(told.map(({ files, gone, component }) => [files.length, gone, component]), [[2, undefined, 'main.A']]);
  await answer(program(8, 'main.B', [file('main.mos', 'aa')], { gone: ['b.mos'] }));
  assert.deepEqual(told[1], {
    type: 'files', files: [{ path: 'main.mos', text: 'aa' }], gone: ['b.mos'], packages: undefined, component: 'main.B', isFromHere: false, spot: at(3),
  });
  assert.equal(questions.length, 0);
  assert.equal(feed.uri('main.mos'), 'file:///a/main.mos');
  assert.equal(feed.uri('b.mos'), undefined);
  assert.equal(feed.package, 'a');
});

test('a new page or a new server begins with everything', async () => {
  const { feed, questions, told, answer } = begin();
  feed.want(at(1));
  await answer(program(7, null, [file('main.mos', 'a')], {}));
  feed.want(at(2));
  // Whoever answers now isn't there any more.
  feed.forget();
  feed.want(at(2));
  await answer(program(8, null));
  assert.equal(told.length, 1);
  assert.deepEqual(questions.map(({ have }) => have), [undefined]);
  await answer(program(1, null, [file('main.mos', 'a')], {}));
  assert.equal(told.length, 2);
});

test('without an answer there is a sentence, and the next question is asked', async () => {
  const { feed, questions, told, answer } = begin();
  feed.want(at(1));
  feed.want(at(2));
  await answer(new Error('This version of mosaic is too old.'));
  await answer(null);
  assert.deepEqual(told, [
    { type: 'nothing', why: 'This version of mosaic is too old.' },
    { type: 'nothing', why: 'file:///a/main.mos has nothing' },
  ]);
  feed.want(at(3));
  assert.equal(questions.length, 1);
});

test('a click in the panel moves the cursor, and the panel goes on with what it shows', async () => {
  const { feed, told, answer } = begin();
  const last = () => told.at(-1).isFromHere;
  feed.want(at(1));
  await answer(program(1, null, [], {}));
  assert.equal(last(), false);
  // A question is on its way when somebody clicks.
  feed.want(at(1));
  feed.arrive(at(20));
  await answer(program(2, null));
  assert.equal(last(), true);
  await answer(program(3, 'main.Row'));
  assert.equal(last(), true);
  // As long as the cursor is in the same component.
  feed.want(at(21));
  await answer(program(4, 'main.Row'));
  assert.equal(last(), true);
  feed.want(at(40));
  await answer(program(5, 'main.Other'));
  assert.equal(last(), false);
  feed.want(at(20));
  await answer(program(6, 'main.Row'));
  assert.equal(last(), false);
});
