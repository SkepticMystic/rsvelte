import assert from 'node:assert/strict';
import { test } from 'node:test';
import { setImmediate } from 'node:timers/promises';
import { setFlagsFromString } from 'node:v8';
import { runInNewContext } from 'node:vm';

import { syntaxTree } from './syntax-tree.js';

const literal = (index: number) => (index << 3) | 4;
const array = (length: number) => (length << 3) | 5;
const object = (index: number) => (index << 3) | 6;

/** The tokens of a tree too deep for the stack, after it threw. */
function tooDeep(): WeakRef<Uint32Array> {
	const tokens = new Uint32Array(1_000_000).fill(array(1));
	const transfer = { tokens, literals: '[]', kinds: '[]', epoch: 4, first: 0, keys: '[]' };
	assert.throws(() => syntaxTree(transfer), RangeError);
	return new WeakRef(tokens);
}

test('a tree too deep for the stack is not kept, and the next one is read', async () => {
	setFlagsFromString('--expose-gc');
	const collect: () => void = runInNewContext('gc');
	const kept = tooDeep();
	// A new `WeakRef` holds its target until the current job ends.
	await setImmediate();
	collect();
	assert.equal(kept.deref() === undefined, true, 'the tokens are still held');
	const tokens = Uint32Array.of(object(0), literal(0));
	const transfer = { tokens, literals: '[1.5]', kinds: '[]', epoch: 5, first: 0, keys: '[["a"]]' };
	assert.deepEqual(syntaxTree(transfer), { a: 1.5 });
});
