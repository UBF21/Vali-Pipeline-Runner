import assert from 'node:assert/strict';
import { test } from 'node:test';

import pg from 'pg';

import { createStore } from '../src/notes.js';

test('guarda y lee una nota en Postgres', async () => {
  const client = new pg.Client({ connectionString: process.env.DATABASE_URL });
  await client.connect();
  try {
    const store = await createStore(client);
    const id = await store.add('desde la prueba');
    assert.deepEqual((await store.all()).at(-1), { id, text: 'desde la prueba' });
  } finally {
    await client.end();
  }
});
