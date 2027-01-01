// Prueba del motor sin editor: `node js/prueba.js`. Instala dos extensiones de
// mentira (una CommonJS y una ESM) y revisa lo que el motor responde.
const cp = require('child_process'), fs = require('fs'), os = require('os'), path = require('path'), assert = require('assert');
const tmp = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'tx-motor-'))), dir = path.join(tmp, 'ext'), root = path.join(tmp, 'proyecto'), file = path.join(root, 'a.js');
const put = (p, s) => { fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p, typeof s === 'string' ? s : JSON.stringify(s)); };
put(path.join(dir, 'yo.uno', 'package.json'), { name: 'uno', publisher: 'yo', version: '1.0.0', main: './m', activationEvents: ['onLanguage:javascript'], contributes: { commands: [{ command: 'uno.hola', title: '%t%' }], configuration: { properties: { 'uno.palabra': { type: 'string', default: 'hola' } } } } });
put(path.join(dir, 'yo.uno', 'package.nls.json'), { t: 'Saludar' });
put(path.join(dir, 'yo.uno', 'm.js'), `const v = require('vscode');
exports.activate = c => {
  const ds = v.languages.createDiagnosticCollection('uno');
  const ver = d => ds.set(d.uri, d.getText().includes('ñu') ? [new v.Diagnostic(new v.Range(d.positionAt(d.getText().indexOf('ñu')), d.positionAt(d.getText().indexOf('ñu') + 2)), 'hay un ñu', 1)] : []);
  v.workspace.textDocuments.forEach(ver); v.workspace.onDidChangeTextDocument(e => ver(e.document));
  c.subscriptions.push(v.commands.registerCommand('uno.hola', async () => { const r = await v.window.showQuickPick(['a', 'b']); v.window.showInformationMessage(v.workspace.getConfiguration('uno').get('palabra') + ' ' + r); }));
  v.languages.registerCompletionItemProvider('javascript', { provideCompletionItems: () => [{ label: 'árbol', kind: 2, insertText: new v.SnippetString('árbol($1)') }, { label: 'zorro' }] }, '.');
  v.languages.registerHoverProvider({ language: 'javascript' }, { provideHover: (d, p) => new v.Hover(new v.MarkdownString('**' + d.getText(d.getWordRangeAtPosition(p)) + '**')) });
};`);
put(path.join(dir, 'yo.dos', 'package.json'), { name: 'dos', publisher: 'yo', version: '1.0.0', type: 'module', main: './m.js', activationEvents: ['onStartupFinished'] });
put(path.join(dir, 'yo.dos', 'm.js'), `import * as v from 'vscode'; import { TextEdit, Range } from 'vscode';
export function activate() { v.languages.registerDocumentFormattingEditProvider('javascript', { provideDocumentFormattingEdits: d => [TextEdit.replace(new Range(0, 0, d.lineCount, 0), d.getText().replace(/ +/g, ' '))] }); }`);
let text = 'let  ñandú = 1;\nlet b = ñandú;\n', v = 1;
put(file, text);
const p = cp.spawn(process.execPath, [path.join(__dirname, 'motor.js')], { stdio: ['pipe', 'pipe', 'inherit'] });
const S = m => p.stdin.write(JSON.stringify(m) + '\n'), got = []; let wake = () => { }, b = '';
p.stdout.on('data', d => { b += d; const l = b.split('\n'); b = l.pop(); got.push(...l.map(x => JSON.parse(x))); wake(); });
const die = setTimeout(() => { console.error('sin respuesta. Llegó:', got); p.kill(); process.exit(1); }, 15000);
const wait = async f => { for (;;) { const i = got.findIndex(f); if (i >= 0) return got.splice(0, i + 1)[i]; await new Promise(r => wake = r); } };
(async () => {
  S({ t: 'init', root, dir, conf: path.join(tmp, 'conf'), dark: true }); S({ t: 'open', path: file, text, v, tab: 2 });
  // Una carpeta nueva no corre nada hasta que se confía en ella.
  await wait(m => m.t === 'msg' && /Alt\+M/.test(m.text)); S({ t: 'do', what: 'reply' });
  S({ t: 'reply', rid: (await wait(m => m.t === 'pick')).rid, value: 1 });
  assert.deepEqual((await wait(m => m.t === 'ready' && m.commands.length)).commands, [{ id: 'uno.hola', title: 'Saludar' }]);
  await new Promise(r => setTimeout(r, 300));
  S({ t: 'active', path: file, l0: 1, c0: 10, l: 1, c: 10 }); S({ t: 'cmd', id: 'uno.hola' });
  S({ t: 'reply', rid: (await wait(m => m.t === 'pick')).rid, value: 1 }); assert.equal((await wait(m => m.t === 'msg')).text, 'hola b');
  S({ t: 'do', what: 'hover' }); assert.equal((await wait(m => m.t === 'info')).text, 'ñandú');
  S({ t: 'do', what: 'format' }); const e = await wait(m => m.t === 'edit'); assert.equal(e.v, v); assert.equal(e.edits[0].text, 'let ñandú = 1;\n');
  S({ t: 'reply', rid: e.rid, value: false });
  text += 'ñandú; ñu'; S({ t: 'change', path: file, text, v: ++v, dirty: true });
  const d = (await wait(m => m.t === 'diag')).items[0]; assert.deepEqual([d.l, d.c, d.c2, d.sev], [2, 9, 12, 1]); // en bytes: la ñ ocupa dos
  text += '\ná'; S({ t: 'change', path: file, text, v: ++v, dirty: true }); S({ t: 'complete', rid: 7, path: file, l: 3, c: 2 });
  const c = await wait(m => m.t === 'comp'); assert.equal(c.rid, 7); assert.equal(c.items.length, 1); assert.equal(c.items[0].insert, 'árbol($1)'); assert.equal(c.items[0].snippet, true);
  p.stdin.end(); await new Promise(r => p.on('exit', r)); clearTimeout(die); fs.rmSync(tmp, { recursive: true }); console.log('motor bien');
})().catch(e => { console.error(e); p.kill(); process.exit(1); });
