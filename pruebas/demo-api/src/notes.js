const MAX_LENGTH = 200;

export function validateNote(text) {
  if (typeof text !== 'string' || text.trim() === '') return 'la nota está vacía';
  if (text.length > MAX_LENGTH) return `la nota supera ${MAX_LENGTH} caracteres`;
  return null;
}

export async function createStore(client) {
  await client.query('CREATE TABLE IF NOT EXISTS notes (id serial PRIMARY KEY, text text NOT NULL)');
  return {
    add: async (text) => (await client.query('INSERT INTO notes (text) VALUES ($1) RETURNING id', [text])).rows[0].id,
    all: async () => (await client.query('SELECT id, text FROM notes ORDER BY id')).rows,
  };
}
