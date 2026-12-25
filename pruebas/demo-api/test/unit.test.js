import assert from 'node:assert/strict';
import { test } from 'node:test';

import { validateNote } from '../src/notes.js';

test('acepta una nota normal', () => assert.equal(validateNote('comprar pan'), null));
test('rechaza una nota vacía', () => assert.match(validateNote('   '), /vacía/));
test('rechaza una nota demasiado larga', () => assert.match(validateNote('a'.repeat(201)), /supera/));
