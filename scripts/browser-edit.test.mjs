import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { runInNewContext } from 'node:vm';

const script = name => readFileSync(new URL(`../adapters/browser/${name}.js`, import.meta.url), 'utf8');
const sample = 'def f():\n    return 1\n\n\nprint(f"{1}–{2}")';

function editor(view, gap = false) {
  const content = {
    isContentEditable: true,
    innerText: sample.replaceAll('\n\n\n', '\n\n\n\n\n'),
    cmTile: { view },
    closest(selector) {
      if (selector === '.cm-editor .cm-content') return content;
      if (selector === '.cm-editor') return {};
      return null;
    },
    querySelector: selector => gap && selector.includes('.cm-gap') ? {} : null,
    querySelectorAll: () => sample.split('\n').map(textContent => ({ textContent })),
    hasAttribute: () => false,
  };
  const document = {
    activeElement: content,
    querySelector: selector => selector === '.cm-editor' ? { id: 'unfocused' } : null,
  };
  const window = { getSelection: () => null };
  const run = source => runInNewContext(source, { document, window, atob, TextDecoder, TextEncoder });
  return {
    capture: () => JSON.parse(run(script('get_text_and_cursor'))),
    update: text => run(script('set_element_text')
      .replaceAll('{{BASE64_TEXT}}', Buffer.from(text).toString('base64'))
      .replaceAll('{{TARGET_ELEMENT_ID}}', '')),
    cursor: (line, column) => run(script('set_cursor_position')
      .replaceAll('{{TARGET_LINE}}', String(line)).replaceAll('{{TARGET_COL}}', String(column))),
  };
}

test('CM6 without an exposed view preserves consecutive empty lines', () => {
  assert.equal(editor().capture().text, sample);
  assert.equal(editor(null, true).capture().found, false);
});

test('CM6 uses the full document and converts cursor columns to and from Neovim bytes', () => {
  const text = sample + '\nไทย–end';
  const line = { number: 6, from: sample.length + 1, text: 'ไทย–end' };
  const doc = { length: text.length, toString: () => text, lines: 6, lineAt: () => line, line: () => line };
  const head = line.from + 4;
  let transaction;
  const cm = editor({
    state: { doc, selection: { main: { head } } },
    dispatch: update => { transaction = update; },
  }, true);
  const captured = cm.capture();
  assert.equal(captured.text, text);
  assert.deepEqual(captured.cursor, { line: 5, column: Buffer.byteLength('ไทย–') });
  cm.cursor(captured.cursor.line, captured.cursor.column);
  assert.equal(transaction.selection.anchor, head);
  assert.equal(cm.update(text + ' café 𐐀'), 'ok_cm6');
  assert.equal(transaction.changes.to, text.length);
  assert.equal(transaction.changes.insert, text + ' café 𐐀');
});
