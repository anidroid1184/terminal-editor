// Motor de extensiones: corre en Node las extensiones de VS Code escritas en
// JavaScript y les ofrece un módulo `vscode` hecho a la medida de tx y txb.
// Habla con el editor por la entrada y la salida estándar: un objeto JSON por
// línea. El editor cuenta columnas en bytes UTF-8 y VS Code en UTF-16: la
// conversión se hace aquí, para que las dos versiones del editor sean simples.
'use strict';
const fs = require('fs'), path = require('path'), os = require('os'), cp = require('child_process');
const Module = require('module'), crypto = require('crypto'), { pathToFileURL, fileURLToPath } = require('url');

// ---- Comunicación ----
const rawOut = process.stdout.write.bind(process.stdout);
const send = m => { rawOut(JSON.stringify(m) + '\n'); };
const logs = new Map(); // canales de salida: nombre -> texto
function log(name, s) {
  if (process.env.TX_REGISTRO) try { fs.appendFileSync(process.env.TX_REGISTRO, `[${name}] ${s}`); } catch { }
  const t = (logs.get(name) || '') + s;
  logs.set(name, t.length > 400000 ? t.slice(-300000) : t);
}
const str = x => x instanceof Error ? x.stack || x.message : typeof x === 'string' ? x : require('util').inspect(x, { depth: 3 });
const note = (...a) => log('tx', a.map(str).join(' ') + '\n');
// Lo que una extensión escriba por su cuenta no debe mezclarse con los mensajes.
process.stdout.write = (b, e, f) => { log('tx', String(b)); const g = typeof e === 'function' ? e : f; if (g) g(); return true; };
for (const k of ['log', 'info', 'warn', 'error', 'debug', 'trace', 'dir']) console[k] = note;
process.on('uncaughtException', note);
process.on('unhandledRejection', note);
const realExit = process.exit.bind(process);
process.exit = c => { note('una extensión quiso cerrar el motor', c); };
let rids = 0;
const waits = new Map();
const ask = m => new Promise(ok => { const rid = ++rids; waits.set(rid, ok); send({ ...m, rid }); });
const sleep = ms => new Promise(f => setTimeout(f, ms));
const within = (p, ms, or) => Promise.race([Promise.resolve(p), sleep(ms).then(() => or)]);
async function quiet(f, or) { try { return await f(); } catch (e) { if (!(e && e.name === 'Canceled')) note(e); return or; } }

// ---- Tipos del módulo vscode ----
const api = {};
const ENUMS = `TextEditorSelectionChangeKind=1|Keyboard,Mouse,Command
TextEditorCursorStyle=1|Line,Block,Underline,LineThin,BlockOutline,UnderlineThin
TextEditorLineNumbersStyle=Off,On,Relative,Interval
TextEditorRevealType=Default,InCenter,InCenterIfOutsideViewport,AtTop
OverviewRulerLane=Left:1,Center:2,Right:4,Full:7
DecorationRangeBehavior=OpenOpen,ClosedClosed,OpenClosed,ClosedOpen
EndOfLine=1|LF,CRLF
QuickPickItemKind=-1|Separator,Default
InputBoxValidationSeverity=1|Info,Warning,Error
CodeActionTriggerKind=1|Invoke,Automatic
DocumentHighlightKind=Text,Read,Write
SymbolKind=File,Module,Namespace,Package,Class,Method,Property,Field,Constructor,Enum,Interface,Function,Variable,Constant,String,Number,Boolean,Array,Object,Key,Null,EnumMember,Struct,Event,Operator,TypeParameter
SymbolTag=1|Deprecated
SignatureHelpTriggerKind=1|Invoke,TriggerCharacter,ContentChange
CompletionItemKind=Text,Method,Function,Constructor,Field,Variable,Class,Interface,Module,Property,Unit,Value,Enum,Keyword,Snippet,Color,File,Reference,Folder,EnumMember,Constant,Struct,Event,Operator,TypeParameter,User,Issue
CompletionItemTag=1|Deprecated
CompletionTriggerKind=Invoke,TriggerCharacter,TriggerForIncompleteCompletions
InlineCompletionTriggerKind=Invoke,Automatic
InlayHintKind=1|Type,Parameter
FoldingRangeKind=1|Comment,Imports,Region
DocumentPasteTriggerKind=Automatic,PasteAs
IndentAction=None,Indent,IndentOutdent,Outdent
SyntaxTokenType=Other,Comment,String,RegEx
ConfigurationTarget=1|Global,Workspace,WorkspaceFolder
DiagnosticSeverity=Error,Warning,Information,Hint
DiagnosticTag=1|Unnecessary,Deprecated
LanguageStatusSeverity=Information,Warning,Error
ViewColumn=Active:-1,Beside:-2,One:1,Two:2,Three:3,Four:4,Five:5,Six:6,Seven:7,Eight:8,Nine:9
StatusBarAlignment=1|Left,Right
TerminalLocation=1|Panel,Editor
TerminalShellExecutionCommandLineConfidence=Low,Medium,High
ExtensionKind=1|UI,Workspace
ExtensionMode=1|Production,Development,Test
ColorThemeKind=1|Light,Dark,HighContrast,HighContrastLight
TaskRevealKind=1|Always,Silent,Never
TaskPanelKind=1|Shared,Dedicated,New
ShellQuoting=1|Escape,Strong,Weak
TaskScope=1|Global,Workspace
FileType=Unknown:0,File:1,Directory:2,SymbolicLink:64
FilePermission=1|Readonly
FileChangeType=1|Changed,Created,Deleted
UIKind=1|Desktop,Web
LogLevel=Off,Trace,Debug,Info,Warning,Error
TreeItemCollapsibleState=None,Collapsed,Expanded
TreeItemCheckboxState=Unchecked,Checked
TerminalExitReason=Unknown,Shutdown,Process,User,Extension
EnvironmentVariableMutatorType=1|Replace,Append,Prepend
ProgressLocation=SourceControl:1,Window:10,Notification:15
QuickInputButtonLocation=1|Title,Inline,Input
TextDocumentChangeReason=1|Undo,Redo
TextDocumentSaveReason=1|Manual,AfterDelay,FocusOut
TimelineTriggerKind=1|Invoke,Automatic
NotebookEditorRevealType=Default,InCenter,InCenterIfOutsideViewport,AtTop
NotebookCellKind=1|Markup,Code
NotebookControllerAffinity=1|Default,Preferred
NotebookCellStatusBarAlignment=1|Left,Right
DebugConsoleMode=Separate,MergeWithParent
DebugConfigurationProviderTriggerKind=1|Initial,Dynamic
CommentThreadCollapsibleState=Collapsed,Expanded
CommentMode=Editing,Preview
CommentThreadState=Unresolved,Resolved
TestRunProfileKind=1|Run,Debug,Coverage
ChatResultFeedbackKind=Unhelpful,Helpful
LanguageModelChatMessageRole=1|User,Assistant
LanguageModelChatToolMode=1|Auto,Required`;
for (const l of ENUMS.split('\n')) {
  const [name, r] = l.split('='), e = api[name] = {};
  const [a, b] = r.includes('|') ? r.split('|') : ['0', r];
  b.split(',').forEach((x, i) => { const [k, v] = x.split(':'); const n = v === undefined ? +a + i : +v; e[k] = n; e[n] = k; });
}
// Clases que solo guardan lo que reciben: nombre y parámetros en orden.
const PLAIN = `ThemeIcon id color|ThemeColor id|CodeLens range command|EvaluatableExpression range expression
InlineValueText range text|InlineValueVariableLookup range variableName caseSensitiveLookup|InlineValueEvaluatableExpression range expression
DocumentHighlight range kind|NotebookEdit range newCells|SemanticTokens data resultId|SemanticTokensEdits edits resultId|SemanticTokensEdit start deleteCount data
ParameterInformation label documentation|InlineCompletionItem insertText range command|InlineCompletionList items|DocumentLink range target
Color red green blue alpha|ColorInformation range color|ColorPresentation label|InlayHintLabelPart value|InlayHint position label kind
FoldingRange start end kind|SelectionRange range parent|CallHierarchyItem kind name detail uri range selectionRange|CallHierarchyIncomingCall from fromRanges
CallHierarchyOutgoingCall to fromRanges|TypeHierarchyItem kind name detail uri range selectionRange|LinkedEditingRanges ranges wordPattern
DocumentDropEdit insertText title kind|DocumentPasteEdit insertText title kind|DiagnosticRelatedInformation location message|TerminalLink startIndex length tooltip
TerminalProfile options|FileDecoration badge tooltip color|TaskGroup id label|CustomExecution callback|DataTransferItem value|TimelineItem label timestamp
NotebookRange start end|NotebookCellOutputItem data mime|NotebookCellOutput items metadata|NotebookCellData kind value languageId|NotebookData cells
NotebookCellStatusBarItem text alignment|DebugAdapterExecutable command args options|DebugAdapterServer port host|DebugAdapterNamedPipeServer path
DebugAdapterInlineImplementation implementation|Breakpoint enabled condition hitCondition logMessage|SourceBreakpoint location enabled condition
FunctionBreakpoint functionName enabled condition|DebugThread session threadId|DebugStackFrame session threadId frameId|TestTag id|TestRunRequest include exclude profile continuous
TestMessageStackFrame label uri position|TestMessage message|TestCoverageCount covered total|FileCoverage uri statementCoverage branchCoverage declarationCoverage
StatementCoverage executed location branches|BranchCoverage executed location label|DeclarationCoverage name executed location|TabInputText uri|TabInputTextDiff original modified
TabInputCustom uri viewType|TabInputWebview viewType|TabInputNotebook uri notebookType|TabInputNotebookDiff original modified notebookType|TabInputTerminal|TelemetryTrustedValue value
ChatRequestTurn prompt command references participant|ChatResponseTurn response result participant|ChatResponseMarkdownPart value|ChatResponseFileTreePart value baseUri
ChatResponseAnchorPart value title|ChatResponseProgressPart value|ChatResponseReferencePart value iconPath|ChatResponseCommandButtonPart value|LanguageModelChatMessage role content name
McpStdioServerDefinition label command args env version|McpHttpServerDefinition label uri headers version|LanguageModelToolCallPart callId name input
LanguageModelToolResultPart callId content|LanguageModelTextPart value|LanguageModelPromptTsxPart value|LanguageModelToolResult content|LanguageModelDataPart data mimeType`;
for (const d of PLAIN.split(/[|\n]/)) {
  const [name, ...ps] = d.split(' ');
  api[name] = { [name]: class { constructor(...a) { ps.forEach((p, i) => { if (a[i] !== undefined || i < 2) this[p] = a[i]; }); } } }[name];
}
api.ThemeIcon.File = new api.ThemeIcon('file'); api.ThemeIcon.Folder = new api.ThemeIcon('folder');
api.QuickInputButtons = { Back: { iconPath: new api.ThemeIcon('arrow-left') } };
api.LanguageModelChatMessage.User = (c, n) => new api.LanguageModelChatMessage(1, c, n);
api.LanguageModelChatMessage.Assistant = (c, n) => new api.LanguageModelChatMessage(2, c, n);
for (const [k, i] of [['Clean', 'clean'], ['Build', 'build'], ['Rebuild', 'rebuild'], ['Test', 'test']]) api.TaskGroup[k] = new api.TaskGroup(i, k);

class Disposable {
  constructor(f) { this._f = f; }
  static from(...a) { return new Disposable(() => a.forEach(x => x && x.dispose && x.dispose())); }
  dispose() { const f = this._f; this._f = null; if (f) return f(); }
  [Symbol.dispose || Symbol('dispose')]() { this.dispose(); }
}
class EventEmitter {
  constructor() {
    this._l = new Set();
    this.event = (f, self, subs) => {
      const g = self ? f.bind(self) : f, x = { g };
      this._l.add(x);
      const d = new Disposable(() => this._l.delete(x));
      if (Array.isArray(subs)) subs.push(d);
      return d;
    };
  }
  fire(e) { for (const x of [...this._l]) { try { const r = x.g(e); if (r && r.catch) r.catch(note); } catch (e) { note(e); } } }
  dispose() { this._l.clear(); }
}
class CancellationTokenSource {
  constructor(parent) {
    const e = this._e = new EventEmitter();
    this.token = { isCancellationRequested: false, onCancellationRequested: (f, s, d) => this.token.isCancellationRequested ? (setTimeout(f, 0), new Disposable()) : e.event(f, s, d) };
    if (parent) parent.onCancellationRequested(() => this.cancel());
  }
  cancel() { if (!this.token.isCancellationRequested) { this.token.isCancellationRequested = true; this._e.fire(); } }
  dispose(c) { if (c) this.cancel(); this._e.dispose(); }
}
class CancellationError extends Error { constructor() { super('Canceled'); this.name = 'Canceled'; } }

class Position {
  constructor(l, c) { if (l < 0 || c < 0) throw new Error('posición inválida'); this.line = l; this.character = c; }
  static is(p) { return !!p && typeof p.line === 'number' && typeof p.character === 'number'; }
  compareTo(o) { return this.line - o.line || this.character - o.character; }
  isBefore(o) { return this.compareTo(o) < 0; } isBeforeOrEqual(o) { return this.compareTo(o) <= 0; }
  isAfter(o) { return this.compareTo(o) > 0; } isAfterOrEqual(o) { return this.compareTo(o) >= 0; }
  isEqual(o) { return this.compareTo(o) === 0; }
  translate(a = 0, b = 0) { if (a && typeof a === 'object') { b = a.characterDelta || 0; a = a.lineDelta || 0; } return new Position(this.line + a, this.character + b); }
  with(a = this.line, b = this.character) { if (a && typeof a === 'object') { b = a.character ?? this.character; a = a.line ?? this.line; } return new Position(a, b); }
  toJSON() { return { line: this.line, character: this.character }; }
}
const P = p => p instanceof Position ? p : new Position(Math.max(0, p.line), Math.max(0, p.character));
class Range {
  constructor(a, b, c, d) {
    if (typeof a === 'number') { a = new Position(a, b); b = new Position(c, d); }
    a = P(a); b = P(b);
    [this.start, this.end] = a.compareTo(b) <= 0 ? [a, b] : [b, a];
  }
  static is(r) { return !!r && Position.is(r.start) && Position.is(r.end); }
  get isEmpty() { return this.start.isEqual(this.end); }
  get isSingleLine() { return this.start.line === this.end.line; }
  contains(x) { return x.start ? this.contains(x.start) && this.contains(x.end) : this.start.compareTo(x) <= 0 && this.end.compareTo(x) >= 0; }
  isEqual(o) { return this.start.isEqual(o.start) && this.end.isEqual(o.end); }
  intersection(o) { const a = this.start.isAfter(o.start) ? this.start : P(o.start), b = this.end.isBefore(o.end) ? this.end : P(o.end); return a.isAfter(b) ? undefined : new Range(a, b); }
  union(o) { return new Range(this.start.isBefore(o.start) ? this.start : o.start, this.end.isAfter(o.end) ? this.end : o.end); }
  with(a = this.start, b = this.end) { if (a && !Position.is(a)) { b = a.end || this.end; a = a.start || this.start; } return new Range(a, b); }
  toJSON() { return [this.start, this.end]; }
}
const R = r => r instanceof Range ? r : new Range(r.start, r.end);
class Selection extends Range {
  constructor(a, b, c, d) { if (typeof a === 'number') { a = new Position(a, b); b = new Position(c, d); } super(a, b); this.anchor = P(a); this.active = P(b); }
  get isReversed() { return this.anchor.isAfter(this.active); }
}
const enc = s => encodeURIComponent(s).replace(/[!'()*]/g, c => '%' + c.charCodeAt(0).toString(16).toUpperCase());
const dec = s => { try { return decodeURIComponent(s); } catch { return s; } };
class Uri {
  constructor(s, a, p, q, f) { this.scheme = s || 'file'; this.authority = a || ''; this.path = p || ''; this.query = q || ''; this.fragment = f || ''; if ((this.scheme === 'file' || this.authority) && this.path[0] !== '/') this.path = '/' + this.path; }
  static parse(s) { const m = /^(([^:/?#]+?):)?(\/\/([^/?#]*))?([^?#]*)(\?([^#]*))?(#(.*))?/.exec(String(s)); return new Uri(m[2], dec(m[4] || ''), dec(m[5] || ''), dec(m[7] || ''), dec(m[9] || '')); }
  static file(p) { if (path.sep === '\\') p = p.replace(/\\/g, '/'); return new Uri('file', '', p[0] === '/' ? p : '/' + p); }
  static from(c) { return new Uri(c.scheme, c.authority, c.path, c.query, c.fragment); }
  static joinPath(u, ...s) { return u.with({ path: path.posix.join(u.path || '/', ...s) }); }
  static isUri(u) { return u instanceof Uri || !!u && typeof u.scheme === 'string' && typeof u.path === 'string' && typeof u.with === 'function'; }
  static revive(c) { return c ? Uri.from(c) : c; }
  get fsPath() { let p = this.path; if (this.authority && this.scheme === 'file') p = '//' + this.authority + p; else if (/^\/[A-Za-z]:/.test(p)) p = p[1].toLowerCase() + p.slice(2); return path.sep === '\\' ? p.replace(/\//g, '\\') : p; }
  with(c) { const g = k => c[k] === undefined ? this[k] : c[k] || ''; return new Uri(g('scheme'), g('authority'), g('path'), g('query'), g('fragment')); }
  toString(raw) {
    const e = raw ? s => s : enc;
    return this.scheme + ':' + (this.authority || this.scheme === 'file' ? '//' : '') + (raw ? this.authority : enc(this.authority).replace(/%3A/g, ':').replace(/%40/g, '@')) + this.path.split('/').map(e).join('/')
      + (this.query ? '?' + e(this.query) : '') + (this.fragment ? '#' + e(this.fragment) : '');
  }
  toJSON() { return { $mid: 1, fsPath: this.fsPath, external: this.toString(), path: this.path, scheme: this.scheme, ...this.authority && { authority: this.authority }, ...this.query && { query: this.query }, ...this.fragment && { fragment: this.fragment } }; }
}
class Location { constructor(u, r) { this.uri = u; this.range = r && (r.start ? R(r) : new Range(r, r)); } }
class RelativePattern { constructor(b, p) { this.baseUri = typeof b === 'string' ? Uri.file(b) : b.uri || b; this.base = this.baseUri.fsPath; this.pattern = p; } }
class TextEdit {
  constructor(r, t) { this.range = r; this.newText = t; }
  static replace(r, t) { return new TextEdit(r, t); } static insert(p, t) { return new TextEdit(new Range(p, p), t); } static delete(r) { return new TextEdit(r, ''); }
  static setEndOfLine(e) { const x = new TextEdit(new Range(0, 0, 0, 0), ''); x.newEol = e; return x; }
}
class SnippetTextEdit { constructor(r, s) { this.range = r; this.snippet = s; } static replace(r, s) { return new SnippetTextEdit(r, s); } static insert(p, s) { return new SnippetTextEdit(new Range(p, p), s); } }
class WorkspaceEdit {
  constructor() { this._o = []; }
  get size() { return this.entries().length; }
  _add(u, e) { this._o.push({ k: 'text', uri: u, edit: e }); }
  replace(u, r, t) { this._add(u, new TextEdit(r, t)); } insert(u, p, t) { this._add(u, TextEdit.insert(p, t)); } delete(u, r) { this._add(u, TextEdit.delete(r)); }
  has(u) { return this._o.some(o => o.k === 'text' && o.uri.toString() === u.toString()); }
  get(u) { return this._o.filter(o => o.k === 'text' && o.uri.toString() === u.toString()).map(o => o.edit); }
  set(u, es) { this._o = this._o.filter(o => o.k !== 'text' || o.uri.toString() !== u.toString()); for (const e of es || []) this._add(u, Array.isArray(e) ? e[0] : e); }
  entries() { const m = new Map(); for (const o of this._o) if (o.k === 'text') { const k = o.uri.toString(); if (!m.has(k)) m.set(k, [o.uri, []]); m.get(k)[1].push(o.edit); } return [...m.values()]; }
  createFile(u, o) { this._o.push({ k: 'create', uri: u, o: o || {} }); } deleteFile(u, o) { this._o.push({ k: 'delete', uri: u, o: o || {} }); } renameFile(a, b, o) { this._o.push({ k: 'rename', uri: a, to: b, o: o || {} }); }
}
class SnippetString {
  constructor(v) { this.value = v || ''; this._n = 1; }
  static isSnippetString(x) { return x instanceof SnippetString; }
  _e(s) { return String(s).replace(/[$}\\]/g, '\\$&'); }
  _in(v) { if (typeof v === 'function') { const s = new SnippetString(); s._n = this._n; v(s); this._n = s._n; return s.value; } return this._e(v); }
  appendText(s) { this.value += this._e(s); return this; }
  appendTabstop(n = this._n++) { this.value += '$' + n; return this; }
  appendPlaceholder(v, n = this._n++) { this.value += '${' + n + ':' + this._in(v) + '}'; return this; }
  appendChoice(v, n = this._n++) { this.value += '${' + n + '|' + v.map(x => x.replace(/[|\\,]/g, '\\$&')).join(',') + '|}'; return this; }
  appendVariable(n, d) { this.value += '${' + n + (d === undefined ? '' : ':' + this._in(d)) + '}'; return this; }
}
class MarkdownString {
  constructor(v, icons) { this.value = v || ''; this.supportThemeIcons = !!icons; this.isTrusted = undefined; this.supportHtml = false; }
  static isMarkdownString(x) { return !!x && typeof x.value === 'string'; }
  appendText(s) { this.value += s.replace(/[\\`*_{}[\]()#+\-!~]/g, '\\$&').replace(/\n/g, '\n\n'); return this; }
  appendMarkdown(s) { this.value += s; return this; }
  appendCodeblock(s, l) { this.value += '\n```' + (l || '') + '\n' + s + '\n```\n'; return this; }
}
class Hover { constructor(c, r) { this.contents = Array.isArray(c) ? c : [c]; this.range = r; } }
class Diagnostic { constructor(r, m, s) { this.range = r; this.message = m; this.severity = s === undefined ? 0 : s; } toJSON() { return { severity: api.DiagnosticSeverity[this.severity], message: this.message, range: this.range, source: this.source, code: this.code }; } }
class CompletionItem { constructor(l, k) { this.label = l; this.kind = k; } }
class CompletionList { constructor(i, inc) { this.items = i || []; this.isIncomplete = !!inc; } }
class SignatureInformation { constructor(l, d) { this.label = l; this.documentation = d; this.parameters = []; } }
class SignatureHelp { constructor() { this.signatures = []; this.activeSignature = 0; this.activeParameter = 0; } }
class SymbolInformation { constructor(n, k, c, l, u) { this.name = n; this.kind = k; if (c instanceof Range) { this.location = new Location(l, c); this.containerName = u || ''; } else { this.containerName = c; this.location = l; } } }
class DocumentSymbol { constructor(n, d, k, r, s) { this.name = n; this.detail = d; this.kind = k; this.range = r; this.selectionRange = s; this.children = []; } }
class CodeActionKind {
  constructor(v) { this.value = v; }
  append(p) { return new CodeActionKind(this.value ? this.value + '.' + p : p); }
  contains(o) { return this.value === '' || o.value === this.value || o.value.startsWith(this.value + '.'); }
  intersects(o) { return this.contains(o) || o.contains(this); }
}
for (const [k, v] of Object.entries({ Empty: '', QuickFix: 'quickfix', Refactor: 'refactor', RefactorExtract: 'refactor.extract', RefactorInline: 'refactor.inline', RefactorMove: 'refactor.move', RefactorRewrite: 'refactor.rewrite', Source: 'source', SourceOrganizeImports: 'source.organizeImports', SourceFixAll: 'source.fixAll', Notebook: 'notebook' })) CodeActionKind[k] = new CodeActionKind(v);
class DocumentDropOrPasteEditKind extends CodeActionKind { }
for (const [k, v] of Object.entries({ Empty: '', Text: 'text', TextUpdateImports: 'text.updateImports' })) DocumentDropOrPasteEditKind[k] = new DocumentDropOrPasteEditKind(v);
class CodeAction { constructor(t, k) { this.title = t; this.kind = k; } }
class SemanticTokensLegend { constructor(t, m) { this.tokenTypes = t; this.tokenModifiers = m || []; } }
class SemanticTokensBuilder { constructor() { this._d = []; } push() { } build(id) { return new api.SemanticTokens(new Uint32Array(0), id); } }
class TreeItem { constructor(l, s) { if (Uri.isUri(l)) this.resourceUri = l; else this.label = l; this.collapsibleState = s || 0; } }
class DataTransfer { constructor() { this._m = new Map(); } get(k) { return this._m.get(k); } set(k, v) { this._m.set(k, v); } forEach(f) { this._m.forEach((v, k) => f(v, k, this)); } [Symbol.iterator]() { return this._m[Symbol.iterator](); } }
class ProcessExecution { constructor(p, a, o) { this.process = p; this.args = Array.isArray(a) ? a : []; this.options = Array.isArray(a) ? o : a; } }
class ShellExecution { constructor(c, a, o) { if (Array.isArray(a)) { this.command = c; this.args = a; this.options = o; } else { this.commandLine = c; this.options = a; } } }
class Task {
  constructor(d, s, n, src, e, pm) { if (typeof s === 'string') { pm = e; e = src; src = n; n = s; s = 2; } this.definition = d; this.scope = s; this.name = n; this.source = src; this.execution = e; this.problemMatchers = [].concat(pm || []); this.presentationOptions = {}; this.runOptions = {}; this.isBackground = false; }
}
class FileSystemError extends Error { constructor(m) { super(Uri.isUri(m) ? m.toString() : m); this.code = 'Unknown'; this.name = 'FileSystemError'; } }
for (const k of ['FileNotFound', 'FileExists', 'FileNotADirectory', 'FileIsADirectory', 'NoPermissions', 'Unavailable']) FileSystemError[k] = m => { const e = new FileSystemError(m); e.code = k; e.name = k + ' (FileSystemError)'; return e; };
class LanguageModelError extends Error { }
Object.assign(api, { Disposable, EventEmitter, CancellationTokenSource, CancellationError, Position, Range, Selection, Uri, Location, RelativePattern, TextEdit, SnippetTextEdit, WorkspaceEdit, SnippetString, MarkdownString, Hover, Diagnostic, CompletionItem, CompletionList, SignatureInformation, SignatureHelp, SymbolInformation, DocumentSymbol, CodeActionKind, DocumentDropOrPasteEditKind, CodeAction, SemanticTokensLegend, SemanticTokensBuilder, TreeItem, DataTransfer, ProcessExecution, ShellExecution, Task, FileSystemError, LanguageModelError, version: '1.150.0' });

// ---- Estado ----
const S = { root: '', dir: '', conf: '', dark: true, trusted: false, active: null, clip: '' };
const docs = new Map(); // ruta -> documento abierto en el editor
const virt = new Map(); // documentos que una extensión abrió sin mostrarlos
const exts = [];
// Siempre el mismo objeto: los clientes de lenguaje comparan por identidad.
let folders = null;
const folder = () => folders = folders || (S.root ? [Object.freeze({ uri: Uri.file(S.root), name: path.basename(S.root) || S.root, index: 0 })] : []);
const ev = {};
const event = k => (ev[k] = ev[k] || new EventEmitter()).event;
const none = () => new Disposable();
const fire = (k, e) => ev[k] && ev[k].fire(e);
/** Objeto que acepta cualquier cosa sin hacer nada: para paneles y vistas que aquí no existen. */
function ghost() {
  const f = function () { };
  return new Proxy(f, {
    get: (t, k) => k === 'then' || k === Symbol.iterator || k === 'toJSON' ? undefined : k === Symbol.toPrimitive ? () => '' : k in t && k !== 'name' && k !== 'length' ? t[k] : (/^on[A-Z]/.test(String(k)) ? none : t[k] = ghost()),
    apply: () => ghost(),
  });
}

// ---- Patrones de archivos ----
function glob(g) {
  let o = '', d = 0;
  for (let i = 0; i < g.length; i++) {
    const c = g[i];
    if (c === '*') { if (g[i + 1] === '*') { i++; if (g[i + 1] === '/') { i++; o += '(?:.*/)?'; } else o += '.*'; } else o += '[^/]*'; }
    else if (c === '?') o += '[^/]';
    else if (c === '{') { o += '(?:'; d++; } else if (c === '}' && d) { o += ')'; d--; } else if (c === ',' && d) o += '|';
    else if (c === '[' && g.indexOf(']', i) > 0) { const e = g.indexOf(']', i); o += g.slice(i, e + 1).replace('[!', '[^'); i = e; }
    else o += c.replace(/[.+^$()|\\\]{}]/g, '\\$&');
  }
  try { return new RegExp('^' + o + '$'); } catch { return /^$/; }
}
const slash = p => path.sep === '\\' ? p.replace(/\\/g, '/') : p;
function hit(pat, file) {
  if (!pat) return true;
  if (typeof pat === 'string') { const f = slash(file); return glob(pat).test(f) || !pat.startsWith('/') && (glob('**/' + pat).test(f) || S.root && glob(pat).test(slash(path.relative(S.root, file)))); }
  const r = path.relative(pat.base || pat.baseUri && pat.baseUri.fsPath || S.root, file);
  return !r.startsWith('..') && glob(pat.pattern).test(slash(r));
}
function walk(root, f, max = 60000) {
  const q = [root];
  while (q.length && max > 0) {
    const d = q.shift();
    let es; try { es = fs.readdirSync(d, { withFileTypes: true }); } catch { continue; }
    for (const e of es) {
      const p = path.join(d, e.name); max--;
      if (e.isDirectory()) { if (!SKIP.has(e.name)) q.push(p); } else if (f(p) === false) return;
    }
  }
}
const SKIP = new Set(['.git', 'node_modules', 'target', '.venv', 'venv', '__pycache__', '.next', '.cache', '.hg', '.svn']);

// ---- Lenguajes ----
const LANGS = {};
for (const x of 'abap:abap|bat:bat,cmd|bibtex:bib|clojure:clj,cljs,cljc,edn|c:c,i|cpp:cpp,cc,cxx,hpp,hh,hxx,h,ino,inl|csharp:cs,csx|css:css|dart:dart|diff:diff,patch|dockerfile:dockerfile|elixir:ex,exs|erlang:erl,hrl|fsharp:fs,fsi,fsx|go:go|graphql:graphql,gql|groovy:groovy,gradle|handlebars:handlebars,hbs|haskell:hs|html:html,htm,xhtml|ini:ini,cfg,conf,properties|java:java|javascript:js,mjs,cjs,es6|javascriptreact:jsx|json:json,webmanifest,map|jsonc:jsonc|jsonl:jsonl,ndjson|julia:jl|kotlin:kt,kts|latex:tex|less:less|lua:lua|makefile:mk,mak|markdown:md,markdown,mkd|objective-c:m|objective-cpp:mm|ocaml:ml,mli|perl:pl,pm,t|php:php,phtml|powershell:ps1,psm1,psd1|proto3:proto|python:python,py,pyw,pyi|r:r|ruby:rb,rake,gemspec|rust:rs|sass:sass|scala:scala,sc|scss:scss|shellscript:sh,bash,zsh,ksh|sql:sql|svelte:svelte|swift:swift|terraform:tf,tfvars|toml:toml|typescript:ts,mts,cts|typescriptreact:tsx|vb:vb|vue:vue|xml:xml,svg,xsd,xsl,plist|yaml:yml,yaml|zig:zig'.split('|')) { const [l, e] = x.split(':'); for (const k of e.split(',')) LANGS['.' + k] = l; }
const NAMES = { dockerfile: 'dockerfile', makefile: 'makefile', gnumakefile: 'makefile', gemfile: 'ruby', rakefile: 'ruby', '.bashrc': 'shellscript', '.zshrc': 'shellscript', '.profile': 'shellscript', '.gitignore': 'ignore', '.babelrc': 'json', '.eslintrc': 'jsonc', 'tsconfig.json': 'jsonc', 'jsconfig.json': 'jsonc', 'cmakelists.txt': 'cmake', 'cargo.lock': 'toml', 'go.mod': 'go.mod', 'docker-compose.yml': 'dockercompose', 'docker-compose.yaml': 'dockercompose', 'compose.yml': 'dockercompose', 'compose.yaml': 'dockercompose' };
const extLangs = []; // [prueba(nombre, primera línea), id]
function langOf(file, text) {
  const n = path.basename(file).toLowerCase(), first = (text || '').slice(0, 300).split('\n')[0];
  const assoc = conf('files.associations') || {};
  for (const k in assoc) if (hit(k, file)) return assoc[k];
  // Gana la terminación más larga, como en VS Code: ".html.erb" antes que ".erb".
  let best = '', id = NAMES[n];
  for (const x of extLangs) { const m = x.test(n, file); if (m && m.length > best.length) { best = m; if (!id || m === n) id = x.id; } }
  if (!id) { for (let i = n.indexOf('.'); i >= 0; i = n.indexOf('.', i + 1)) if (LANGS[n.slice(i)]) { id = LANGS[n.slice(i)]; break; } }
  if (!id) id = /^#!.*\bpython/.test(first) ? 'python' : /^#!.*\b(ba|z|da|k)?sh\b/.test(first) ? 'shellscript' : /^#!.*\bnode/.test(first) ? 'javascript' : /^#!.*\bruby/.test(first) ? 'ruby' : 'plaintext';
  return id;
}

// ---- Documentos ----
const b2c = (line, b) => { if (b <= 0) return 0; let i = 0; for (const ch of line) { const n = ch.codePointAt(0); b -= n < 128 ? 1 : n < 2048 ? 2 : n < 65536 ? 3 : 4; if (b < 0) break; i += ch.length; if (!b) break; } return i; };
const c2b = (line, c) => Buffer.byteLength(line.slice(0, c));
const WORD = /(-?\d*\.\d\w*)|([^\s`~!@#%^&*()\-=+[{\]}\\|;:'",.<>/?]+)/g;
class Doc {
  constructor(uri, text, lang, v) { this.uri = uri; this.fileName = uri.scheme === 'file' ? uri.fsPath : uri.path; this.languageId = lang || langOf(this.fileName, text); this.version = v || 1; this.isClosed = false; this.isDirty = false; this.isUntitled = uri.scheme === 'untitled'; this.eol = 1; this.encoding = 'utf8'; this._set(text); }
  _set(t) { this._t = t; this._ls = null; }
  get _l() { return this._ls || (this._ls = this._t.split(/\r\n|\n/)); }
  get _o() { if (this._l._o) return this._l._o; const o = [0]; for (let i = this._t.indexOf('\n'); i >= 0; i = this._t.indexOf('\n', i + 1)) o.push(i + 1); return this._l._o = o; }
  get lineCount() { return this._l.length; }
  getText(r) { if (!r) return this._t; r = this.validateRange(r); return this._t.slice(this.offsetAt(r.start), this.offsetAt(r.end)); }
  lineAt(l) {
    if (typeof l === 'object') l = l.line;
    if (!(l >= 0 && l < this._l.length)) throw new Error('Illegal value for `line`');
    const t = this._l[l], n = this._l.length, k = t.search(/\S/);
    return { lineNumber: l, text: t, range: new Range(l, 0, l, t.length), rangeIncludingLineBreak: l + 1 < n ? new Range(l, 0, l + 1, 0) : new Range(l, 0, l, t.length), firstNonWhitespaceCharacterIndex: k < 0 ? t.length : k, isEmptyOrWhitespace: k < 0 };
  }
  offsetAt(p) { p = this.validatePosition(p); return this._o[p.line] + p.character; }
  positionAt(n) { n = Math.max(0, Math.min(n, this._t.length)); const o = this._o; let a = 0, b = o.length - 1; while (a < b) { const m = (a + b + 1) >> 1; if (o[m] <= n) a = m; else b = m - 1; } return new Position(a, Math.min(n - o[a], this._l[a].length)); }
  validatePosition(p) { const l = Math.max(0, Math.min(p.line, this._l.length - 1)); if (l !== p.line) return new Position(l, p.line < 0 ? 0 : this._l[l].length); return new Position(l, Math.max(0, Math.min(p.character, this._l[l].length))); }
  validateRange(r) { return new Range(this.validatePosition(r.start), this.validatePosition(r.end)); }
  getWordRangeAtPosition(p, re) {
    p = this.validatePosition(p);
    re = new RegExp((re || WORD).source, ((re || WORD).flags.replace(/[gy]/g, '')) + 'g');
    for (let m; (m = re.exec(this._l[p.line]));) { if (!m[0]) { re.lastIndex++; continue; } if (m.index <= p.character && m.index + m[0].length >= p.character) return new Range(p.line, m.index, p.line, m.index + m[0].length); if (m.index > p.character) break; }
  }
  async save() { return this.uri.scheme === 'file' && docs.has(this.fileName) ? !!(await ask({ t: 'save', path: this.fileName })) : false; }
  _pos(l, c) { l = Math.max(0, Math.min(l, this._l.length - 1)); return new Position(l, b2c(this._l[l], c)); }
  _at(p) { p = this.validatePosition(p); return [p.line, c2b(this._l[p.line], p.character)]; }
}
const editors = new Map();
function editorOf(d) {
  let e = editors.get(d);
  if (e) return e;
  let sel = new Selection(0, 0, 0, 0);
  const opt = { tabSize: 4, indentSize: 4, insertSpaces: true, cursorStyle: 1, lineNumbers: 1 };
  const opts = new Proxy(opt, { set(t, k, v) { if (v !== undefined && t[k] !== v) { t[k] = v; if (k === 'tabSize' || k === 'insertSpaces') later('ind' + d.fileName, 5, () => send({ t: 'indent', path: d.fileName, size: Number(opt.tabSize) || 4, tabs: !opt.insertSpaces })); } return true; } });
  e = {
    document: d, viewColumn: 1, _sel(s) { sel = s; }, _opt: opt,
    get selection() { return sel; }, set selection(s) { sel = s; show(d, s); },
    get selections() { return [sel]; }, set selections(s) { sel = s[0]; show(d, sel); },
    get visibleRanges() { return [new Range(Math.max(0, sel.active.line - 40), 0, Math.min(d.lineCount - 1, sel.active.line + 60), 0)]; },
    get options() { return opts; }, set options(o) { Object.assign(opts, o); },
    async edit(f) {
      const es = [];
      f({ replace: (r, t) => es.push(new TextEdit(r.start ? R(r) : new Range(r, r), t)), insert: (p, t) => es.push(TextEdit.insert(p, t)), delete: r => es.push(TextEdit.delete(r)), setEndOfLine() { } });
      return applyText(d, es);
    },
    async insertSnippet(s, at) { const r = at ? (at.start ? at : Array.isArray(at) ? at[0].start ? at[0] : new Range(at[0], at[0]) : new Range(at, at)) : sel; const [a, b] = [d._at(r.start), d._at(r.end)]; return !!(await ask({ t: 'snippet', path: d.fileName, l: a[0], c: a[1], l2: b[0], c2: b[1], text: s.value })); },
    setDecorations() { }, revealRange(r) { show(d, new Selection(r.start, r.start)); }, show() { }, hide() { },
  };
  editors.set(d, e);
  return e;
}
function show(d, s) { const a = d._at(s.start), b = d._at(s.end); send({ t: 'open', path: d.fileName, l: b[0], c: b[1], l0: a[0], c0: a[1] }); }
/** Parte un reemplazo grande en los renglones que de verdad cambian: el cursor no salta. */
function shrink(d, e) {
  const a = d.getText(e.range), b = e.newText.replace(/\r\n/g, '\n');
  if (a === b) return [];
  if (a.length < 200 && !a.includes('\n')) return [new TextEdit(e.range, b)];
  const x = a.split(/(?<=\n)/), y = b.split(/(?<=\n)/);
  let s = 0; while (s < x.length && s < y.length && x[s] === y[s]) s++;
  let z = 0; while (z < x.length - s && z < y.length - s && x[x.length - 1 - z] === y[y.length - 1 - z]) z++;
  const X = x.slice(s, x.length - z), Y = y.slice(s, y.length - z), base = d.offsetAt(e.range.start), off = [0];
  for (const l of x) off.push(off[off.length - 1] + l.length);
  const out = [], put = (i, j, t) => out.push(new TextEdit(new Range(d.positionAt(base + off[s + i]), d.positionAt(base + off[s + j])), t));
  if (X.length * Y.length > 4e6) { put(0, X.length, Y.join('')); return out; }
  const w = Y.length + 1, L = new Uint16Array((X.length + 1) * w);
  for (let i = X.length - 1; i >= 0; i--) for (let j = Y.length - 1; j >= 0; j--) L[i * w + j] = X[i] === Y[j] ? L[(i + 1) * w + j + 1] + 1 : Math.max(L[(i + 1) * w + j], L[i * w + j + 1]);
  for (let i = 0, j = 0; i < X.length || j < Y.length;) {
    if (i < X.length && j < Y.length && X[i] === Y[j]) { i++; j++; continue; }
    const i0 = i, j0 = j;
    while ((i < X.length || j < Y.length) && !(i < X.length && j < Y.length && X[i] === Y[j])) { if (j >= Y.length || i < X.length && L[(i + 1) * w + j] >= L[i * w + j + 1]) i++; else j++; }
    put(i0, i, Y.slice(j0, j).join(''));
  }
  return out;
}
async function applyText(d, edits, extra) {
  const es = edits.filter(e => e && e.range && (e.newText !== undefined || e.snippet)).flatMap(e => shrink(d, { range: d.validateRange(e.range), newText: e.snippet ? e.snippet.value.replace(/\$\{?\d+:?([^}]*)\}?/g, '$1') : e.newText }));
  if (!es.length) return true;
  const list = es.map((e, i) => ({ i, a: d._at(e.range.start), b: d._at(e.range.end), text: e.newText })).sort((x, y) => y.a[0] - x.a[0] || y.a[1] - x.a[1] || y.i - x.i);
  if (!docs.has(d.fileName)) return false;
  return !!(await ask({ t: 'edit', path: d.fileName, v: d.version, edits: list.map(x => ({ l: x.a[0], c: x.a[1], l2: x.b[0], c2: x.b[1], text: x.text })), ...extra }));
}
async function applyEdit(w) {
  if (!w) return false;
  let ok = true, disk = 0;
  for (const o of w._o) {
    if (o.k === 'text' || o.uri.scheme !== 'file') continue;
    const p = o.uri.fsPath;
    try {
      if (o.k === 'create') { if (!fs.existsSync(p) || o.o.overwrite) { fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p, o.o.contents ? Buffer.from(o.o.contents) : ''); } else if (!o.o.ignoreIfExists) ok = false; }
      else if (o.k === 'rename') { if (fs.existsSync(o.to.fsPath) && !o.o.overwrite) { ok = false; } else { fs.mkdirSync(path.dirname(o.to.fsPath), { recursive: true }); fs.renameSync(p, o.to.fsPath); } }
      else if (o.k === 'delete') fs.rmSync(p, { recursive: !!o.o.recursive });
      disk++;
    } catch (e) { note(e); ok = false; }
  }
  for (const [u, es] of w.entries()) {
    const d = docs.get(u.fsPath);
    if (d) { ok = await applyText(d, es) && ok; continue; }
    if (u.scheme !== 'file') { ok = false; continue; }
    try {
      const raw = fs.existsSync(u.fsPath) ? fs.readFileSync(u.fsPath, 'utf8') : '', t = new Doc(u, raw);
      const s = es.filter(e => e.range).map((e, i) => ({ i, a: t.offsetAt(e.range.start), b: t.offsetAt(e.range.end), n: e.newText || '' })).sort((x, y) => y.a - x.a || y.i - x.i);
      let r = raw; for (const e of s) r = r.slice(0, e.a) + e.n + r.slice(e.b);
      fs.writeFileSync(u.fsPath, r); disk++;
    } catch (e) { note(e); ok = false; }
  }
  if (disk) send({ t: 'disk', n: disk });
  return ok;
}
async function openDoc(u) {
  if (typeof u === 'string') u = Uri.file(u);
  if (!u || !Uri.isUri(u)) { const o = u || {}; const d = new Doc(new Uri('untitled', '', 'Sin nombre ' + ++rids), o.content || '', o.language || 'plaintext'); virt.set(d.uri.toString(), d); return d; }
  if (u.scheme === 'file' && docs.has(u.fsPath)) return docs.get(u.fsPath);
  const k = u.toString();
  let text;
  if (u.scheme === 'file') text = await fs.promises.readFile(u.fsPath, 'utf8');
  else if (contents.has(u.scheme)) text = await contents.get(u.scheme).provideTextDocumentContent(u, new CancellationTokenSource().token) || '';
  else if (virt.has(k)) return virt.get(k);
  else if (u.scheme === 'untitled') text = '';
  else throw new Error('no sé abrir ' + k);
  const old = virt.get(k);
  if (old && old._t === text) return old;
  const d = new Doc(u, text);
  virt.set(k, d);
  if (virt.size > 60) virt.delete(virt.keys().next().value);
  setTimeout(() => { activateFor('onLanguage:' + d.languageId); fire('open', d); }, 0);
  return d;
}
const contents = new Map();
/** Muestra un documento que no está en disco guardándolo en un archivo temporal. */
function showText(name, text) { const d = fs.mkdtempSync(path.join(os.tmpdir(), 'tx-')); const p = path.join(d, name.replace(/[^\w.\- áéíóúñ]/gi, '_')); fs.writeFileSync(p, text); send({ t: 'open', path: p, l: 0, c: 0 }); }
async function showDoc(d, o) {
  if (Uri.isUri(d)) d = await openDoc(d);
  const s = o && o.selection ? R(o.selection) : null;
  if (d.uri.scheme !== 'file') { showText(path.basename(d.uri.path) || 'texto', d.getText()); return editorOf(d); }
  if (!docs.has(d.fileName) || S.active !== d.fileName) { const a = s ? d._at(s.start) : null; await ask({ t: 'open', path: d.fileName, l: a ? a[0] : -1, c: a ? a[1] : 0 }); }
  else if (s) show(d, s);
  return editorOf(docs.get(d.fileName) || d);
}

// ---- Configuración ----
function jsonc(s) {
  let o = '', i = 0;
  while (i < s.length) {
    const c = s[i];
    if (c === '"') { let j = i + 1; while (j < s.length && s[j] !== '"') j += s[j] === '\\' ? 2 : 1; o += s.slice(i, j + 1); i = j + 1; }
    else if (c === '/' && s[i + 1] === '/') { while (i < s.length && s[i] !== '\n') i++; }
    else if (c === '/' && s[i + 1] === '*') { const j = s.indexOf('*/', i + 2); i = j < 0 ? s.length : j + 2; }
    else if (c === ',' && /^(\s|\/\/[^\n]*\n|\/\*[^]*?\*\/)*[}\]]/.test(s.slice(i + 1, i + 2000))) i++;
    else { o += c; i++; }
  }
  return JSON.parse(o);
}
const readJson = (p, or) => { try { return jsonc(fs.readFileSync(p, 'utf8').replace(/^\uFEFF/, '')); } catch (e) { if (e.code !== 'ENOENT') note(p, e.message); return or; } };
const DEFAULTS = {
  'editor.tabSize': 4, 'editor.insertSpaces': true, 'editor.detectIndentation': true, 'editor.formatOnSave': false, 'editor.formatOnSaveMode': 'file', 'editor.formatOnType': false, 'editor.formatOnPaste': false, 'editor.defaultFormatter': null, 'editor.codeActionsOnSave': {}, 'editor.wordWrap': 'off', 'editor.rulers': [], 'editor.fontSize': 14, 'editor.quickSuggestions': { other: 'on', comments: 'off', strings: 'off' }, 'editor.suggest.snippetsPreventQuickSuggestions': false, 'editor.semanticHighlighting.enabled': false, 'editor.linkedEditing': false, 'editor.inlayHints.enabled': 'off',
  'files.eol': '\n', 'files.encoding': 'utf8', 'files.exclude': { '**/.git': true, '**/.DS_Store': true }, 'files.associations': {}, 'files.watcherExclude': {}, 'files.insertFinalNewline': false, 'files.trimTrailingWhitespace': false, 'files.trimFinalNewlines': false, 'files.autoSave': 'off', 'files.maxMemoryForLargeFilesMB': 4096,
  'search.exclude': { '**/node_modules': true }, 'search.followSymlinks': true, 'http.proxy': '', 'http.proxyStrictSSL': true, 'http.proxyAuthorization': null, 'http.systemCertificates': true, 'telemetry.telemetryLevel': 'off', 'telemetry.enableTelemetry': false, 'workbench.colorTheme': 'tx', 'window.zoomLevel': 0, 'terminal.integrated.env.linux': {}, 'terminal.integrated.env.osx': {}, 'terminal.integrated.env.windows': {}, 'git.path': null, 'git.enabled': true, 'emmet.includeLanguages': {}, 'extensions.ignoreRecommendations': true, 'json.schemaDownload.enable': true,
};
const layers = [{ ...DEFAULTS }, {}, {}]; // de fábrica, del usuario, de la carpeta
const userFile = () => path.join(S.conf, 'settings.json');
const workFile = () => path.join(S.root, '.vscode', 'settings.json');
function loadConf() { layers[1] = readJson(userFile(), {}) || {}; layers[2] = S.trusted && S.root ? readJson(workFile(), {}) || {} : {}; }
const plainObj = x => !!x && typeof x === 'object' && !Array.isArray(x);
const mix = (a, b) => { if (!plainObj(a) || !plainObj(b)) return b; const o = { ...a }; for (const k in b) o[k] = k in o ? mix(o[k], b[k]) : b[k]; return o; };
function put(t, key, v) {
  const ps = key.split('.'); let o = t;
  for (const p of ps.slice(0, -1)) { if (!plainObj(o[p])) o[p] = {}; o = o[p]; }
  const k = ps[ps.length - 1]; o[k] = k in o ? mix(o[k], v) : v;
}
function treeOf(ls, lang) {
  const t = {};
  for (const l of ls) for (const k in l) if (k[0] !== '[') put(t, k, l[k]);
  if (lang) for (const l of ls) for (const k in l) if (k[0] === '[' && k.includes('[' + lang + ']')) for (const j in l[k]) put(t, j, l[k][j]);
  return t;
}
const dig = (t, key) => { if (!key) return t; for (const p of key.split('.')) { if (!plainObj(t) || !(p in t)) return undefined; t = t[p]; } return t; };
const conf = (k, lang) => dig(treeOf(layers, lang), k);
const copy = x => x === undefined || x === null || typeof x !== 'object' ? x : JSON.parse(JSON.stringify(x));
function scopeLang(s) { return !s ? undefined : s.languageId || (Uri.isUri(s) ? (docs.get(s.fsPath) || {}).languageId : s.uri && (docs.get(s.uri.fsPath) || {}).languageId); }
function getConfiguration(section, scope) {
  const lang = scopeLang(scope), full = k => section ? section + '.' + k : k, t = treeOf(layers, lang), at = copy(dig(t, section));
  const c = {
    get(k, d) { const v = k === undefined ? at : copy(dig(t, full(k))); return v === undefined ? d : v; },
    has: k => dig(t, full(k)) !== undefined,
    inspect(k) { const g = i => copy(dig(treeOf([layers[i]]), full(k))), l = i => lang ? copy(dig(treeOf([Object.fromEntries(Object.entries(layers[i]).filter(x => x[0][0] === '['))], lang), full(k))) : undefined; return { key: full(k), defaultValue: g(0), globalValue: g(1), workspaceValue: g(2), workspaceFolderValue: undefined, defaultLanguageValue: l(0), globalLanguageValue: l(1), workspaceLanguageValue: l(2), languageIds: lang ? [lang] : [] }; },
    async update(k, v, target, inLang) { await setConf(full(k), v, target === true || target === 1 || !S.root ? 1 : target === false || target === 2 || target === 3 ? 2 : layers[2][full(k)] !== undefined ? 2 : 1, inLang && lang); },
  };
  return Object.assign(plainObj(at) ? Object.fromEntries(Object.entries(at).filter(([k]) => !(k in c))) : {}, c);
}
async function setConf(key, v, layer, lang) {
  const file = layer === 1 ? userFile() : workFile();
  let j = {}, had = false;
  try { const s = fs.readFileSync(file, 'utf8'); had = true; j = JSON.parse(s); } catch (e) {
    // Con comentarios no se reescribe: se perderían. Vale solo mientras el editor siga abierto.
    if (had) { j = null; note('no se guardó ' + key + ' porque ' + file + ' tiene comentarios'); }
  }
  const mod = o => { const t = lang ? o['[' + lang + ']'] = o['[' + lang + ']'] || {} : o; if (v === undefined) delete t[key]; else t[key] = v; };
  const old = layers.map(x => x);
  layers[layer] = copy(layers[layer]); mod(layers[layer]);
  if (j) { mod(j); try { fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, JSON.stringify(j, null, 2) + '\n'); } catch (e) { note(e); } }
  confChanged(old);
}
function confChanged(old) {
  const a = treeOf(old), b = treeOf(layers), langs = JSON.stringify(Object.entries({ ...old[1], ...old[2] }).filter(x => x[0][0] === '[')) !== JSON.stringify(Object.entries({ ...layers[1], ...layers[2] }).filter(x => x[0][0] === '['));
  fire('conf', { affectsConfiguration: s => langs || JSON.stringify(dig(a, s)) !== JSON.stringify(dig(b, s)) });
}

// ---- Comandos ----
const cmds = new Map(), HELP = new Map();
function registerCommand(id, f, self) { cmds.set(id, self ? f.bind(self) : f); return new Disposable(() => cmds.delete(id)); }
async function run(id, ...a) {
  if (!cmds.has(id)) await activateFor('onCommand:' + id);
  if (cmds.has(id)) return cmds.get(id)(...a);
  if (HELP.has(id)) return HELP.get(id)(...a);
  if (/^(workbench|editor|_|list|notebook|vscode|cursor|set|markdown|explorer|files?|revealIn|search|debug|testing|interactive|git)\b/.test(id)) { note('comando de VS Code que aquí no existe: ' + id); return undefined; }
  throw new Error(`command '${id}' not found`);
}
const curDoc = () => docs.get(S.active);
const curEd = () => curDoc() && editorOf(curDoc());
const B = (ids, f) => ids.split(' ').forEach(i => HELP.set(i, f));
B('vscode.open vscode.openFolder', (u, o) => { u = typeof u === 'string' ? Uri.parse(u) : u; return !u ? undefined : /^https?$/.test(u.scheme) ? openExternal(u) : showDoc(u, plainObj(o) ? o : undefined); });
B('vscode.diff', (a, b) => showDoc(b));
B('setContext', () => { });
B('editor.action.trimTrailingWhitespace', () => inTurn(() => curDoc() && trim(curDoc())));
B('editor.action.insertFinalNewLine', () => inTurn(() => curDoc() && lastLine(curDoc())));
// De a uno: cada cambio se calcula sobre el texto que dejó el anterior.
let turn = Promise.resolve();
const inTurn = f => turn = turn.then(f, f);
const trim = d => applyText(d, d._l.flatMap((l, i) => { const n = l.trimEnd().length; return n < l.length ? [TextEdit.delete(new Range(i, n, i, l.length))] : []; }));
const lastLine = d => d._t && !d._t.endsWith('\n') ? applyText(d, [TextEdit.insert(new Position(d.lineCount - 1, 1e9), '\n')]) : true;
B('editor.action.formatDocument', () => ops.format());
B('editor.action.quickFix editor.action.codeAction', () => ops.fix());
B('editor.action.rename', () => ops.rename());
B('editor.action.goToReferences editor.action.referenceSearch.trigger', () => ops.refs());
B('editor.action.revealDefinition', () => ops.def());
B('editor.action.showReferences editor.action.goToLocations', (u, p, l) => pickPlace('Referencias', l));
B('workbench.action.openSettings workbench.action.openSettingsJson workbench.action.openGlobalSettings workbench.action.openWorkspaceSettings', () => { if (!fs.existsSync(userFile())) fs.writeFileSync(userFile(), '{\n}\n'); send({ t: 'open', path: userFile(), l: 0, c: 0 }); });
B('workbench.action.reloadWindow workbench.action.restartExtensionHost', () => send({ t: 'restart' }));
B('workbench.action.files.save', () => curDoc() && curDoc().save());
B('vscode.executeDocumentSymbolProvider', async u => (await each('symbols', await openDoc(u), (p, d, t) => p.provideDocumentSymbols(d, t))).flat());
B('vscode.executeDefinitionProvider', async (u, p) => (await each('def', await openDoc(u), (x, d, t) => x.provideDefinition(d, p, t))).flat());
B('vscode.executeReferenceProvider', async (u, p) => (await each('refs', await openDoc(u), (x, d, t) => x.provideReferences(d, p, { includeDeclaration: true }, t))).flat());
B('vscode.executeHoverProvider', async (u, p) => each('hover', await openDoc(u), (x, d, t) => x.provideHover(d, p, t)));
B('vscode.executeFormatDocumentProvider', async (u, o) => { const d = await openDoc(u), f = (await formatters(d))[0]; return f && f.run(d, o, new CancellationTokenSource().token); });
B('vscode.executeCodeActionProvider', async (u, r, k) => actions(await openDoc(u), r, k && new CodeActionKind(k)));
B('vscode.executeCompletionItemProvider', async (u, p, ch) => new CompletionList((await each('comp', await openDoc(u), (x, d, t) => x.provideCompletionItems(d, p, t, { triggerKind: ch ? 1 : 0, triggerCharacter: ch }))).flatMap(x => x.items || x)));
function openExternal(u) {
  u = String(u); const c = process.platform === 'darwin' ? 'open' : process.platform === 'win32' ? 'explorer' : 'xdg-open';
  if (!/^(https?|mailto):/i.test(u)) return false;
  try { cp.spawn(c, [u], { stdio: 'ignore', detached: true }).on('error', () => say('Abre esta dirección: ' + u)).unref(); return true; } catch { return false; }
}

// ---- Proveedores de lenguaje ----
const provs = {};
const reg = kind => (sel, p, ...x) => { const o = { sel, p, x }; (provs[kind] = provs[kind] || []).push(o); later('refresh', 200, () => fire('provs')); return new Disposable(() => { provs[kind] = provs[kind].filter(y => y !== o); }); };
function match(sel, d) {
  if (Array.isArray(sel)) return Math.max(0, ...sel.map(s => match(s, d)));
  if (typeof sel === 'string') return sel === d.languageId ? 10 : sel === '*' ? 5 : 0;
  if (!sel) return 0;
  let n = 0;
  if (sel.notebookType) return 0;
  if (sel.scheme) { if (sel.scheme === d.uri.scheme) n = 10; else if (sel.scheme === '*') n = 5; else return 0; }
  if (sel.language) { if (sel.language === d.languageId) n = 10; else if (sel.language === '*') n = Math.max(n, 5); else return 0; }
  if (sel.pattern) { if (hit(sel.pattern, d.fileName)) n = 10; else return 0; }
  return n;
}
const fit = (kind, d) => (provs[kind] || []).map((o, i) => ({ o, i, n: match(o.sel, d) })).filter(x => x.n).sort((a, b) => b.n - a.n || b.i - a.i).map(x => x.o);
async function each(kind, d, f, ms = 8000) {
  const c = new CancellationTokenSource();
  const r = await Promise.all(fit(kind, d).map(o => within(quiet(() => f(o.p, d, c.token, o)), ms)));
  c.cancel();
  return r.filter(x => x !== undefined && x !== null);
}
const timers = {};
function later(k, ms, f) { clearTimeout(timers[k]); timers[k] = setTimeout(f, ms); }

// Errores y avisos
const colls = new Set(), dirtyDiag = new Set();
function collection(name) {
  const m = new Map(), c = {
    name: name || 'tx',
    set(u, ds) { if (Array.isArray(u)) { const g = new Map(); for (const [x, y] of u) { const k = x.toString(); if (!y) g.set(k, [x, []]); else { if (!g.has(k)) g.set(k, [x, []]); g.get(k)[1].push(...y); } } for (const [x, y] of g.values()) c.set(x, y); return; } if (!ds || !ds.length) { c.delete(u); return; } m.set(u.toString(), [u, Object.freeze([...ds])]); touch(u); },
    delete(u) { if (m.delete(u.toString())) touch(u); }, clear() { const a = [...m.values()]; m.clear(); a.forEach(x => touch(x[0])); },
    forEach(f) { for (const [u, d] of m.values()) f(u, d, c); }, get: u => (m.get(u.toString()) || [])[1], has: u => m.has(u.toString()), dispose() { c.clear(); colls.delete(c); },
    [Symbol.iterator]: () => m.values()[Symbol.iterator](), _m: m,
  };
  colls.add(c); return c;
}
function touch(u) { dirtyDiag.add(u.toString()); if (!timers.diag) timers.diag = setTimeout(flushDiag, 40); }
const diagsOf = u => { const k = u.toString(), o = []; for (const c of colls) if (c._m.has(k)) o.push(...c._m.get(k)[1]); return o; };
function flushDiag() {
  timers.diag = null; const us = [...dirtyDiag].map(u => Uri.parse(u)); dirtyDiag.clear();
  for (const u of us) if (u.scheme === 'file') sendDiag(u);
  fire('diags', { uris: us });
}
function sendDiag(u) {
  const d = docs.get(u.fsPath);
  send({
    t: 'diag', path: u.fsPath, items: diagsOf(u).filter(x => x.severity !== 3).slice(0, 500).map(x => {
      const r = x.range, a = d ? d._at(r.start) : [r.start.line, r.start.character], b = d ? d._at(r.end) : [r.end.line, r.end.character];
      const code = plainObj(x.code) ? x.code.value : x.code;
      return { l: a[0], c: a[1], l2: b[0], c2: b[1], sev: x.severity || 0, text: one(String(x.message).split('\n\n')[0]), src: [x.source, code].filter(y => y !== undefined && y !== null && y !== '').join(' ') };
    })
  });
}
const one = s => String(s).replace(/\s+/g, ' ').trim();

// Formato
async function formatters(d) {
  const o = fit('format', d).map(x => ({ id: owner(x.p) || x.x0, run: (d, op, t) => x.p.provideDocumentFormattingEdits(d, op, t) }));
  for (const x of fit('formatRange', d)) { const id = owner(x.p); if (!o.some(y => y.id === id)) o.push({ id, run: (d, op, t) => x.p.provideDocumentRangeFormattingEdits(d, new Range(0, 0, d.lineCount, 0), op, t) }); }
  const want = String(conf('editor.defaultFormatter', d.languageId) || '').toLowerCase();
  const i = o.findIndex(x => x.id && x.id.toLowerCase() === want);
  if (i >= 0) return [o[i]];
  return o;
}
const owners = new WeakMap();
const owner = p => owners.get(p);
const fmtOpts = d => ({ tabSize: editorOf(d)._opt.tabSize, insertSpaces: editorOf(d)._opt.insertSpaces });
async function format(d, auto) {
  let f = await formatters(d);
  if (!f.length) return auto ? undefined : say(`Ninguna extensión instalada le da formato a ${d.languageId}`, true);
  if (f.length > 1 && !auto) {
    const n = await pick('¿Con cuál extensión dar formato? Queda guardado para ' + d.languageId, f.map(x => ({ label: titleOf(x.id), detail: x.id })));
    if (n < 0) return;
    f = [f[n]]; await setConf('editor.defaultFormatter', f[0].id, 1, d.languageId);
  }
  const v = d.version, es = await within(f[0].run(d, fmtOpts(d), new CancellationTokenSource().token), auto ? 4000 : 20000);
  if (d.version !== v) return;
  if (!es || !es.length) return auto ? undefined : say(es ? 'El archivo ya tiene buen formato' : 'La extensión no devolvió cambios' + hintLog());
  return applyText(d, es);
}
const hintLog = () => '. Mira "Extensiones: ver su registro"';

// Acciones y arreglos rápidos
async function actions(d, r, only) {
  const ctx = { diagnostics: diagsOf(d.uri).filter(x => R(x.range).intersection(r)), only, triggerKind: 1 };
  return (await each('actions', d, async (p, d, t, o) => (await p.provideCodeActions(d, r, ctx, t) || []).map(a => ({ a, p })))).flat().filter(({ a }) => a && !a.disabled && (!only || a.kind && only.contains(a.kind)));
}
async function act({ a, p }) {
  if (typeof a.command === 'string') return run(a.command, ...a.arguments || []);
  if (!a.edit && p.resolveCodeAction) a = await p.resolveCodeAction(a, new CancellationTokenSource().token) || a;
  if (a.edit) await applyEdit(a.edit);
  if (a.command) await run(a.command.command, ...a.command.arguments || []);
}

// Autocompletado
const KIND = ['texto', 'método', 'función', 'constructor', 'campo', 'variable', 'clase', 'interfaz', 'módulo', 'propiedad', 'unidad', 'valor', 'enum', 'clave', 'snippet', 'color', 'archivo', 'referencia', 'carpeta', 'valor', 'constante', 'estructura', 'evento', 'operador', 'tipo'];
let comp = null, compTok = null;
const score = (q, s) => {
  if (!q) return 0;
  const a = q.toLowerCase(), b = s.toLowerCase();
  if (s.startsWith(q)) return 0; if (b.startsWith(a)) return 1;
  if (b.replace(/^[^\p{L}\p{N}]+/u, '').startsWith(a)) return 2;
  let i = 0; for (const c of b) if (c === a[i]) i++;
  return i >= a.length && b.includes(a[0]) ? b.includes(a) ? 3 : 4 : -1;
};
async function complete(m) {
  const d = docs.get(m.path); if (!d) return;
  const pos = d._pos(m.l, m.c), line = d._l[pos.line], ch = line[pos.character - 1] || '';
  const w = d.getWordRangeAtPosition(pos), from = w && w.start.isBefore(pos) ? w.start.character : pos.character, isWord = from < pos.character;
  const key = d.fileName + ':' + pos.line + ':' + from + ':' + line.slice(0, from);
  if (!(comp && comp.key === key && !comp.incomplete && !m.force)) {
    if (compTok) compTok.cancel();
    const tok = compTok = new CancellationTokenSource(), raw = [];
    const ps = fit('comp', d).filter(o => m.force || isWord || o.x.flat().includes(ch));
    let incomplete = false;
    await Promise.all(ps.map(o => within(quiet(async () => {
      const t = o.x.flat().includes(ch);
      const r = await o.p.provideCompletionItems(d, pos, tok.token, { triggerKind: t ? 1 : 0, triggerCharacter: t ? ch : undefined });
      if (!r) return; if (r.isIncomplete) incomplete = true;
      for (const a of r.items || r) if (a && a.label !== undefined) raw.push({ a, o });
    }), 5000)));
    if (tok.token.isCancellationRequested) return send({ t: 'comp', rid: m.rid, items: [] });
    comp = { key, raw, incomplete };
  }
  const out = [];
  comp.raw.forEach(({ a }, i) => {
    const label = typeof a.label === 'string' ? a.label : a.label.label, r = a.range && (a.range.inserting || a.range) || a.textEdit && a.textEdit.range;
    const c = r && r.start.line === pos.line ? Math.min(r.start.character, pos.character) : from;
    const n = score(line.slice(c, pos.character), a.filterText || label);
    if (n < 0) return;
    const ins = a.insertText !== undefined ? a.insertText : a.textEdit ? a.textEdit.newText : label;
    out.push({ n, pre: !!a.preselect, s: a.sortText || label, x: { label, filter: a.filterText || label, insert: typeof ins === 'string' ? ins : ins.value, snippet: typeof ins !== 'string', c: c2b(line, c), kind: KIND[a.kind || 0] || '', detail: one(a.detail || typeof a.label === 'object' && a.label.description || '').slice(0, 80), i } });
  });
  out.sort((a, b) => (b.pre - a.pre) || a.n - b.n || (a.s < b.s ? -1 : a.s > b.s ? 1 : 0));
  send({ t: 'comp', rid: m.rid, path: d.fileName, l: pos.line, items: out.slice(0, 60).map(o => o.x) });
}
async function took(m) {
  const it = comp && comp.raw[m.i], d = docs.get(m.path); comp = null;
  if (!it || !d) return;
  let { a, o } = it;
  if (o.p.resolveCompletionItem) a = await within(quiet(() => o.p.resolveCompletionItem(a, new CancellationTokenSource().token)), 4000) || a;
  if (a.additionalTextEdits && a.additionalTextEdits.length) await applyText(d, a.additionalTextEdits);
  if (a.command) await run(a.command.command, ...a.command.arguments || []);
}

// Ayuda de parámetros mientras se escribe
let sigOn = false;
function signature() {
  const e = curEd(); if (!e) return;
  const d = e.document, p = e.selection.active, ch = d._l[p.line] ? d._l[p.line][p.character - 1] : '';
  const trig = o => o.x.flatMap(x => plainObj(x) ? [...x.triggerCharacters || [], ...x.retriggerCharacters || []] : x);
  const ps = fit('sig', d); if (!ps.length || !sigOn && !ps.some(o => trig(o).includes(ch))) return;
  later('sig', 90, async () => {
    const r = (await each('sig', d, (x, d, t) => x.provideSignatureHelp(d, p, t, { triggerKind: 1, isRetrigger: sigOn, triggerCharacter: undefined, activeSignatureHelp: undefined }), 2000)).find(x => x.signatures && x.signatures.length);
    const was = sigOn; sigOn = !!r;
    if (!r) { if (was) send({ t: 'hint', text: '' }); return; }
    const s = r.signatures[r.activeSignature || 0] || r.signatures[0], k = s.parameters[s.activeParameter ?? r.activeParameter ?? 0];
    let l = s.label;
    if (k) { const [a, b] = Array.isArray(k.label) ? k.label : [l.indexOf(k.label), l.indexOf(k.label) + k.label.length]; if (a >= 0 && b > a) l = l.slice(0, a) + '«' + l.slice(a, b) + '»' + l.slice(b); }
    send({ t: 'hint', text: one(l) });
  });
}

// ---- Ventanas y avisos ----
const say = (text, err) => { send({ t: 'msg', text: one(plainMd(text)), err: !!err }); };
let pending = null;
const pick = (title, items) => ask({ t: 'pick', title: one(plainMd(title)), items: items.map(x => ({ label: one(icons(x.label)), detail: one(icons(x.detail || '')) })) }).then(n => typeof n === 'number' ? n : -1);
const icons = s => String(s ?? '').replace(/\$\([^)]*\)\s*/g, '');
function message(err) {
  return async (text, ...a) => {
    const modal = plainObj(a[0]) && !('title' in a[0]) ? a.shift() : {}; const btn = a.flat().filter(x => x !== undefined && x !== null);
    note('aviso:', text);
    if (!btn.length) { say(text, err); return undefined; }
    const go = async () => { const n = await pick(text + (modal.detail ? ' ' + modal.detail : ''), btn.map(b => ({ label: typeof b === 'string' ? b : b.title }))); return btn[n]; };
    if (modal.modal) return go();
    // Con botones no se interrumpe a quien está escribiendo: se contesta cuando quiera.
    if (pending) pending.ok(undefined);
    send({ t: 'msg', text: one(plainMd(text)) + ' (Alt+M para responder)', err: !!err });
    return new Promise(ok => { pending = { ok, go }; });
  };
}
const bar = new Set();
function statusItem(id, al, pr) {
  if (typeof id !== 'string') { pr = al; al = id; id = ''; }
  const o = { id, alignment: al || 1, priority: pr || 0, _t: '', _on: false, name: '', tooltip: '', command: undefined, color: undefined, backgroundColor: undefined, accessibilityInformation: undefined, show() { o._on = true; drawBar(); }, hide() { o._on = false; drawBar(); }, dispose() { bar.delete(o); drawBar(); }, get text() { return o._t; }, set text(t) { o._t = t; if (o._on) drawBar(); } };
  bar.add(o); return o;
}
let prog = new Map(), lastBar = '';
function drawBar() {
  later('bar', 60, () => {
    const t = [...prog.values()].filter(Boolean).slice(-1).concat([...bar].filter(o => o._on && o._t).sort((a, b) => a.alignment - b.alignment || b.priority - a.priority).map(o => one(icons(o._t)))).filter(Boolean).join(' · ');
    if (t !== lastBar) send({ t: 'status', text: lastBar = t });
  });
}
async function withProgress(o, f) {
  const k = {}, c = new CancellationTokenSource(); let n = 0;
  const put = m => { prog.set(k, one([o.title, m, n ? Math.round(n) + '%' : ''].filter(Boolean).join(' '))); drawBar(); };
  put('');
  try { return await f({ report: p => { if (p.increment) n = Math.min(100, n + p.increment); put(p.message || ''); } }, c.token); } finally { prog.delete(k); drawBar(); }
}
function output(name, o) {
  const lg = plainObj(o) && o.log, w = s => log(name, String(s)), at = l => (m, ...a) => w(`${new Date().toISOString().slice(11, 19)} [${l}] ${[m, ...a].map(str).join(' ')}\n`);
  w('');
  const c = { name, append: w, appendLine: s => w(s + '\n'), replace: s => logs.set(name, String(s)), clear: () => logs.set(name, ''), show() { }, hide() { }, dispose() { } };
  return lg ? Object.assign(c, { logLevel: 3, onDidChangeLogLevel: none, trace() { }, debug() { }, info: at('info'), warn: at('aviso'), error: at('error') }) : c;
}
async function quickPick(items, o = {}, tok) {
  items = await items; o = o || {};
  const list = items.filter(x => typeof x === 'string' || x.kind !== -1);
  const n = await pick(o.title || o.placeHolder || 'Elige una opción', list.map(x => typeof x === 'string' ? { label: x } : { label: x.label, detail: [x.description, x.detail].filter(Boolean).join(' · ') }));
  return n < 0 ? undefined : o.canPickMany ? [list[n]] : list[n];
}
async function inputBox(o = {}) {
  let value = o.value || '', hint = o.placeHolder || '';
  for (;;) {
    const v = await ask({ t: 'input', title: one(o.prompt || o.title || 'Escribe un valor'), hint: one(hint), value });
    if (typeof v !== 'string') return undefined;
    const bad = o.validateInput && await o.validateInput(v), b = bad && (bad.message || typeof bad === 'string' && bad);
    if (!b || bad.severity && bad.severity < 3) return v;
    value = v; hint = b;
  }
}
function quickInput(isPick) {
  const acc = new EventEmitter(), hide = new EventEmitter(), val = new EventEmitter(), sel = new EventEmitter(), actv = new EventEmitter(); let items = [], open = false, n = 0;
  const q = {
    title: '', placeholder: '', value: '', enabled: true, busy: false, step: undefined, totalSteps: undefined, ignoreFocusOut: false, buttons: [], canSelectMany: false, matchOnDescription: false, matchOnDetail: false, activeItems: [], selectedItems: [], prompt: '', validationMessage: undefined, password: false,
    get items() { return items; }, set items(v) { items = v; if (open) q.show(); },
    onDidAccept: acc.event, onDidHide: hide.event, onDidChangeValue: val.event, onDidChangeSelection: sel.event, onDidChangeActive: actv.event, onDidTriggerButton: none, onDidTriggerItemButton: none,
    show() {
      open = true; const me = ++n;
      later('qi', 30, async () => {
        if (isPick) {
          if (!items.length) return;
          const r = await quickPick(items, { title: q.title || q.placeholder });
          if (me !== n) return; if (r) { q.activeItems = q.selectedItems = [r]; actv.fire([r]); sel.fire([r]); acc.fire(); } else q.hide();
        } else { const r = await inputBox({ title: q.title, prompt: q.prompt, placeHolder: q.placeholder, value: q.value }); if (me !== n) return; if (r === undefined) q.hide(); else { q.value = r; val.fire(r); acc.fire(); } }
      });
    },
    hide() { if (open) { open = false; n++; hide.fire({ reason: 3 }); } }, dispose() { q.hide(); },
  };
  return q;
}
const quote = s => /^[\w@%+=:,./-]+$/.test(s) ? s : "'" + String(s).replace(/'/g, "'\\''") + "'";
const terms = [];
function createTerminal(o, sh, args) {
  if (typeof o !== 'object') o = { name: o, shellPath: sh, shellArgs: args }; o = o || {};
  const cwd = o.cwd ? (typeof o.cwd === 'string' ? o.cwd : o.cwd.fsPath) : '';
  const t = { name: o.name || 'terminal', creationOptions: o, processId: Promise.resolve(undefined), exitStatus: undefined, state: { isInteractedWith: false }, shellIntegration: undefined, sendText(s, nl) { send({ t: 'term', name: t.name, cmd: (t._cd ? '' : cwd && cwd !== S.root ? `cd ${quote(cwd)} && ` : '') + s + (nl === false ? '' : '\r') }); t._cd = true; }, show() { }, hide() { }, dispose() { terms.splice(terms.indexOf(t) >>> 0, 1); fire('termClose', t); } };
  if (o.shellPath && !/\b(ba|z|fi|da)?sh$|powershell|pwsh|cmd/.test(o.shellPath)) t.sendText([o.shellPath, ...[].concat(o.shellArgs || [])].map(quote).join(' '));
  terms.push(t); setTimeout(() => fire('termOpen', t), 0); return t;
}

// ---- Operaciones que pide el editor ----
const plainMd = s => String(s).replace(/\r/g, '').replace(/```[\w+-]*\n?/g, '').replace(/<[^>\n]{1,200}>/g, '').replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/(\*\*|__)(.*?)\1/g, '$2').replace(/`([^`\n]*)`/g, '$1').replace(/^#+\s*/gm, '').replace(/^\s*(---|\*\*\*)\s*$/gm, '').replace(/\\([\\`*_{}[\]()#+\-.!~<>|])/g, '$1').replace(/&nbsp;/g, ' ').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&').replace(/\n{3,}/g, '\n\n').trim();
const mdText = c => typeof c === 'string' ? plainMd(c) : c && c.language ? c.value : plainMd(c && c.value || '');
const places = r => r.flat().filter(Boolean).map(x => x.targetUri ? { uri: x.targetUri, range: x.targetSelectionRange || x.targetRange } : x).filter(x => x.uri);
async function goPlace(x) { const d = await openDoc(x.uri); if (d.uri.scheme === 'file') { const a = d._at(R(x.range).start); send({ t: 'open', path: d.fileName, l: a[0], c: a[1] }); } else showDoc(d); }
async function pickPlace(title, ls) {
  const seen = new Set(); ls = places([ls]).filter(x => { const k = x.uri + JSON.stringify(x.range); return !seen.has(k) && seen.add(k); });
  if (!ls.length) return say('No encontré nada para ese nombre');
  if (ls.length === 1) return goPlace(ls[0]);
  const items = await Promise.all(ls.slice(0, 500).map(async x => { const d = await quiet(() => openDoc(x.uri)), l = x.range.start.line; return { label: d && d._l[l] ? d._l[l].trim().slice(0, 120) || '·' : '·', detail: asRel(x.uri) + ':' + (l + 1) }; }));
  const n = await pick(title, items); if (n >= 0) await goPlace(ls[n]);
}
const at = () => { const e = curEd(); return e && [e.document, e.selection.active, e.selection]; };
const no = what => say('Ninguna extensión instalada ofrece ' + what + ' para este archivo', true);
const ops = {
  async hover() {
    const a = at(); if (!a) return; const [d, p] = a, out = diagsOf(d.uri).filter(x => R(x.range).contains(p)).map(x => (x.source ? x.source + ': ' : '') + x.message);
    for (const h of await each('hover', d, (x, d, t) => x.provideHover(d, p, t))) { const t = h.contents.map(mdText).filter(Boolean).join('\n\n'); if (t) out.push(t); }
    if (!out.length) return fit('hover', d).length ? say('No hay información sobre eso') : no('ayuda');
    send({ t: 'info', title: 'Información', text: out.join('\n\n') });
  },
  def: () => jump('def', 'ir a la definición', (x, d, t, p) => x.provideDefinition(d, p, t)),
  impl: () => jump('impl', 'ir a la implementación', (x, d, t, p) => x.provideImplementation(d, p, t)),
  type: () => jump('type', 'ir al tipo', (x, d, t, p) => x.provideTypeDefinition(d, p, t)),
  refs: () => jump('refs', 'buscar referencias', (x, d, t, p) => x.provideReferences(d, p, { includeDeclaration: true }, t)),
  async rename() {
    const a = at(); if (!a) return; const [d, p] = a, o = fit('rename', d)[0]; if (!o) return no('renombrar');
    const tok = new CancellationTokenSource().token, w = d.getWordRangeAtPosition(p); let old = w ? d.getText(w) : '';
    if (o.p.prepareRename) { const r = await o.p.prepareRename(d, p, tok); if (r) old = r.placeholder || d.getText(r.range || r); }
    const n = await inputBox({ prompt: `Renombrar "${old}" en todo el proyecto`, value: old }); if (!n || n === old) return;
    const e = await o.p.provideRenameEdits(d, p, n, tok); if (!e) return say('No se puede renombrar eso', true);
    const files = e.entries().length; if (await applyEdit(e)) say(`Renombrado en ${files} ${files === 1 ? 'archivo' : 'archivos'}. Los que estén abiertos quedan sin guardar`);
  },
  async fix() {
    const a = at(); if (!a) return; const [d, , s] = a; if (!fit('actions', d).length) return no('arreglos');
    // Sin selección se miran los avisos del renglón completo: no hay que atinarle a la palabra.
    const own = diagsOf(d.uri).filter(x => R(x.range).contains(s.active)), ln = diagsOf(d.uri).filter(x => x.range.start.line === s.active.line);
    const as = await actions(d, s.isEmpty ? own.length ? s : ln.length ? R(ln[0].range) : s : s);
    if (!as.length) return say('No hay arreglos para este punto');
    const n = await pick('¿Qué quieres hacer?', as.map(x => ({ label: x.a.title, detail: typeof x.a.kind === 'object' ? { quickfix: 'arreglo', refactor: 'refactorizar', source: 'archivo' }[x.a.kind.value.split('.')[0]] || '' : '' })));
    if (n >= 0) await act(as[n]);
  },
  format: () => curDoc() ? format(curDoc()) : undefined,
  async autoformat() { const v = !conf('editor.formatOnSave'); await setConf('editor.formatOnSave', v, 1); say(v ? 'Desde ahora se da formato al guardar' : 'Ya no se da formato al guardar'); },
  settings: () => run('workbench.action.openSettings'),
  async reply() { const p = pending; if (!p) return say('No hay avisos por responder'); pending = null; p.ok(await p.go()); },
  async log() { const ks = [...logs.keys()].filter(k => logs.get(k)); const n = await pick('¿Cuál registro?', ks.map(k => ({ label: k === 'tx' ? 'Motor de extensiones' : k }))); if (n >= 0) showText(ks[n] + '.log', logs.get(ks[n])); },
  async trust() { await trustAsk(); },
  async status() { const v = [...bar].filter(o => o._on && o.command); if (!v.length) return say('Las extensiones no tienen botones en la barra'); const n = await pick('Botones de las extensiones', v.map(o => ({ label: o._t, detail: typeof o.tooltip === 'string' ? o.tooltip : '' }))); if (n < 0) return; const c = v[n].command; return typeof c === 'string' ? run(c) : run(c.command, ...c.arguments || []); },
};
async function jump(kind, what, f) { const a = at(); if (!a) return; if (!fit(kind, a[0]).length) return no(what); await pickPlace(what[0].toUpperCase() + what.slice(1), (await each(kind, a[0], (x, d, t) => f(x, d, t, a[1]))).flat()); }

// Al guardar: lo que pidan las extensiones, arreglos automáticos y formato.
async function onSaved(p) {
  const d = docs.get(p); if (!d) return;
  d.isDirty = false;
  const old = layers.map(x => x);
  if (p === userFile() || p === workFile()) { loadConf(); confChanged(old); }
  if (d._quiet) { d._quiet = false; fire('save', d); return; }
  const v = d.version, jobs = [];
  if (ev.will) ev.will.fire({ document: d, reason: 1, waitUntil: x => jobs.push(x) });
  for (const es of await Promise.all(jobs.map(j => within(quiet(() => j), 1500)))) if (Array.isArray(es) && es.length && es[0].range) await applyText(d, es);
  if (conf('files.trimTrailingWhitespace', d.languageId)) await trim(d);
  if (conf('files.insertFinalNewline', d.languageId)) await lastLine(d);
  const on = conf('editor.codeActionsOnSave', d.languageId) || {};
  for (const k of Array.isArray(on) ? on : Object.keys(on).filter(k => on[k] && on[k] !== 'never')) for (const x of (await actions(d, new Range(0, 0, d.lineCount, 0), new CodeActionKind(k))).slice(0, 3)) await quiet(() => act(x));
  if (conf('editor.formatOnSave', d.languageId)) await quiet(() => format(d, true));
  if (d.version !== v && docs.get(p) === d && d.isDirty) { d._quiet = true; await ask({ t: 'save', path: p }); } else fire('save', d);
}

// ---- Módulo vscode: espacios de nombres ----
const asRel = (u, inc) => { const p = typeof u === 'string' ? u : u.fsPath; if (!S.root) return p; const r = path.relative(S.root, p); return r.startsWith('..') || path.isAbsolute(r) ? p : (r || p); };
const wrapFs = f => async (...a) => { try { return await f(...a); } catch (e) { throw ({ ENOENT: FileSystemError.FileNotFound, EEXIST: FileSystemError.FileExists, EACCES: FileSystemError.NoPermissions, EPERM: FileSystemError.NoPermissions, EISDIR: FileSystemError.FileIsADirectory, ENOTDIR: FileSystemError.FileNotADirectory }[e.code] || (x => e))(a[0]); } };
const fp = fs.promises, ft = s => (s.isDirectory() ? 2 : s.isFile() ? 1 : 0) | (s.isSymbolicLink() ? 64 : 0);
const wfs = {
  readFile: wrapFs(async u => new Uint8Array(await fp.readFile(u.fsPath))), writeFile: wrapFs(async (u, b) => { await fp.mkdir(path.dirname(u.fsPath), { recursive: true }); await fp.writeFile(u.fsPath, b); }),
  stat: wrapFs(async u => { const s = await fp.stat(u.fsPath); return { type: ft(s), ctime: s.ctimeMs, mtime: s.mtimeMs, size: s.size }; }),
  readDirectory: wrapFs(async u => (await fp.readdir(u.fsPath, { withFileTypes: true })).map(e => [e.name, ft(e)])), createDirectory: wrapFs(async u => { await fp.mkdir(u.fsPath, { recursive: true }); }),
  delete: wrapFs((u, o) => fp.rm(u.fsPath, { recursive: !!(o && o.recursive) })), rename: wrapFs(async (a, b) => { await fp.mkdir(path.dirname(b.fsPath), { recursive: true }); await fp.rename(a.fsPath, b.fsPath); }), copy: wrapFs((a, b) => fp.cp(a.fsPath, b.fsPath, { recursive: true })), isWritableFileSystem: s => s === 'file' || undefined,
};
// Vigila los cambios en disco solo si alguna extensión lo pide, carpeta por carpeta y con tope.
const watchers = new Set(); let eyes = null;
function look() {
  if (eyes || !S.root) return; eyes = new Map(); const known = new Set(), q = [S.root];
  const add = d => { if (eyes.size >= 1500 || eyes.has(d)) return; try { eyes.set(d, fs.watch(d, (k, n) => n && seen(path.join(d, String(n)))).on('error', () => { const w = eyes.get(d); eyes.delete(d); if (w) w.close(); })); } catch { } };
  const seen = p => later('w' + p, 80, () => { delete timers['w' + p]; if (p.split(path.sep).some(x => SKIP.has(x))) return; let st; try { st = fs.statSync(p); } catch { } const k = !st ? 'del' : known.has(p) ? 'mod' : 'add'; if (st) { known.add(p); if (st.isDirectory()) add(p); } else if (!known.delete(p) && k === 'del') return; for (const w of watchers) if (hit(w.pat, p)) w[k].fire(Uri.file(p)); });
  while (q.length && eyes.size < 1500) { const d = q.shift(); add(d); let es = []; try { es = fs.readdirSync(d, { withFileTypes: true }); } catch { } for (const e of es) { const p = path.join(d, e.name); known.add(p); if (e.isDirectory() && !SKIP.has(e.name)) q.push(p); } }
}
function watcher(pat, a, b, c) { const w = { pat, add: new EventEmitter(), mod: new EventEmitter(), del: new EventEmitter() }; watchers.add(w); later('look', 1500, look); return { ignoreCreateEvents: !!a, ignoreChangeEvents: !!b, ignoreDeleteEvents: !!c, onDidCreate: a ? none : w.add.event, onDidChange: b ? none : w.mod.event, onDidDelete: c ? none : w.del.event, dispose() { watchers.delete(w); } }; }
async function findFiles(inc, exc, max) {
  const o = [], base = typeof inc === 'object' ? inc.base : S.root; if (!base) return o;
  walk(base, p => { if (hit(inc, p) && !(exc && hit(exc, p))) o.push(Uri.file(p)); if (o.length >= (max || 20000)) return false; });
  return o;
}
const stub = (...names) => Object.fromEntries(names.join(' ').split(' ').map(n => [n, /^on[A-Z]/.test(n) ? none : () => ghost()]));
const disp = names => Object.fromEntries(names.split(' ').map(n => [n, () => new Disposable()]));

api.commands = { registerCommand, registerTextEditorCommand: (id, f, self) => registerCommand(id, async (...a) => { const e = curEd(); if (!e) return; const es = []; f.call(self, e, { replace: (r, t) => es.push(new TextEdit(r.start ? R(r) : new Range(r, r), t)), insert: (p, t) => es.push(TextEdit.insert(p, t)), delete: r => es.push(TextEdit.delete(r)), setEndOfLine() { } }, ...a); if (es.length) await applyText(e.document, es); }), executeCommand: run, getCommands: async () => [...cmds.keys(), ...HELP.keys()] };
let noPanel = false;
api.window = {
  ...stub('createTreeView createTextEditorDecorationType showNotebookDocument onDidChangeVisibleNotebookEditors onDidChangeActiveNotebookEditor onDidChangeNotebookEditorSelection onDidChangeNotebookEditorVisibleRanges onDidChangeTextEditorVisibleRanges onDidChangeTextEditorViewColumn onDidChangeTerminalState onDidChangeTerminalShellIntegration onDidStartTerminalShellExecution onDidEndTerminalShellExecution onDidChangeActiveTerminal'),
  ...disp('registerTreeDataProvider registerUriHandler registerWebviewPanelSerializer registerWebviewViewProvider registerCustomEditorProvider registerTerminalLinkProvider registerTerminalProfileProvider registerFileDecorationProvider'),
  createTextEditorDecorationType: () => ({ key: 'd' + ++rids, dispose() { } }),
  createWebviewPanel(k, title) { if (!noPanel) say(`"${title}" es un panel web: en la terminal no se puede mostrar`, true); noPanel = true; const g = ghost(); return new Proxy({ title, viewType: k, visible: false, active: false, viewColumn: 1, options: {}, onDidDispose: none, onDidChangeViewState: none, reveal() { }, dispose() { }, webview: { html: '', options: {}, cspSource: '', asWebviewUri: u => u, postMessage: async () => false, onDidReceiveMessage: none } }, { get: (t, x) => x in t ? t[x] : x === 'then' ? undefined : g[x] }); },
  get activeTextEditor() { return curEd(); }, get visibleTextEditors() { const e = curEd(); return e ? [e] : []; }, visibleNotebookEditors: [], activeNotebookEditor: undefined,
  get terminals() { return terms.slice(); }, get activeTerminal() { return terms[terms.length - 1]; }, state: { focused: true, active: true },
  onDidChangeActiveTextEditor: event('active'), onDidChangeVisibleTextEditors: event('visible'), onDidChangeTextEditorSelection: event('sel'), onDidChangeTextEditorOptions: event('opts'), onDidOpenTerminal: event('termOpen'), onDidCloseTerminal: event('termClose'), onDidChangeWindowState: none, onDidChangeActiveColorTheme: event('theme'),
  get activeColorTheme() { return { kind: S.dark ? 2 : 1 }; },
  get tabGroups() { const tabs = [...docs.values()].map(d => ({ label: path.basename(d.fileName), input: new api.TabInputText(d.uri), isActive: d.fileName === S.active, isDirty: d.isDirty, isPinned: false, isPreview: false })); const g = { isActive: true, viewColumn: 1, tabs, activeTab: tabs.find(t => t.isActive) }; tabs.forEach(t => t.group = g); return { all: [g], activeTabGroup: g, onDidChangeTabs: event('tabs'), onDidChangeTabGroups: none, close: async () => false }; },
  showTextDocument: showDoc, showInformationMessage: message(false), showWarningMessage: message(false), showErrorMessage: message(true), showQuickPick: quickPick, showInputBox: inputBox, createQuickPick: () => quickInput(true), createInputBox: () => quickInput(false),
  showWorkspaceFolderPick: async () => folder()[0], showOpenDialog: async o => { const v = await inputBox({ prompt: (o && o.title) || 'Ruta del archivo o carpeta', value: S.root + path.sep }); return v && fs.existsSync(v) ? [Uri.file(v)] : undefined; }, showSaveDialog: async o => { const v = await inputBox({ prompt: (o && o.title) || 'Guardar en', value: o && o.defaultUri ? o.defaultUri.fsPath : S.root + path.sep }); return v ? Uri.file(v) : undefined; },
  createOutputChannel: output, createStatusBarItem: statusItem, createTerminal, withProgress, withScmProgress: f => withProgress({}, f),
  setStatusBarMessage(t, x) { const k = {}; prog.set(k, one(icons(t))); drawBar(); const d = new Disposable(() => { prog.delete(k); drawBar(); }); if (typeof x === 'number') setTimeout(() => d.dispose(), x); else if (x && x.then) x.then(() => d.dispose(), () => d.dispose()); return d; },
};
api.workspace = {
  ...disp('registerNotebookSerializer registerTaskProvider registerFileSystemProvider registerTimelineProvider registerWorkspaceTimelineProvider'),
  ...stub('onDidChangeNotebookDocument onWillSaveNotebookDocument onDidSaveNotebookDocument onDidOpenNotebookDocument onDidCloseNotebookDocument onWillCreateFiles onWillDeleteFiles onWillRenameFiles onDidCreateFiles onDidDeleteFiles onDidRenameFiles onDidGrantWorkspaceTrust onDidChangeWorkspaceFolders openNotebookDocument'),
  fs: wfs, get rootPath() { return S.root || undefined; }, get workspaceFolders() { const f = folder(); return f.length ? f : undefined; }, get name() { return path.basename(S.root); }, workspaceFile: undefined, get isTrusted() { return S.trusted; }, notebookDocuments: [],
  getWorkspaceFolder: u => { const f = folder()[0]; if (!f || u.scheme !== 'file') return undefined; const r = path.relative(S.root, u.fsPath); return r.startsWith('..') || path.isAbsolute(r) ? undefined : f; },
  asRelativePath: asRel, updateWorkspaceFolders: () => false, createFileSystemWatcher: watcher, findFiles, saveAll: async () => { for (const d of docs.values()) if (d.isDirty) await d.save(); return true; }, save: async u => { const d = docs.get(u.fsPath); return d && await d.save() ? u : undefined; }, saveAs: async () => undefined, applyEdit,
  get textDocuments() { return [...docs.values(), ...virt.values()]; }, openTextDocument: openDoc,
  registerTextDocumentContentProvider: (s, p) => { contents.set(s, p); return new Disposable(() => contents.delete(s)); },
  onDidOpenTextDocument: event('open'), onDidCloseTextDocument: event('close'), onDidChangeTextDocument: event('change'), onWillSaveTextDocument: event('will'), onDidSaveTextDocument: event('save'), getConfiguration, onDidChangeConfiguration: event('conf'),
  decode: async b => Buffer.from(b).toString('utf8'), encode: async s => new Uint8Array(Buffer.from(s, 'utf8')),
};
api.languages = {
  ...disp('registerInlineCompletionItemProvider registerCodeLensProvider registerEvaluatableExpressionProvider registerInlineValuesProvider registerDocumentHighlightProvider registerWorkspaceSymbolProvider registerDocumentSemanticTokensProvider registerDocumentRangeSemanticTokensProvider registerOnTypeFormattingEditProvider registerDocumentLinkProvider registerColorProvider registerInlayHintsProvider registerFoldingRangeProvider registerSelectionRangeProvider registerCallHierarchyProvider registerTypeHierarchyProvider registerLinkedEditingRangeProvider registerDocumentDropEditProvider registerDocumentPasteEditProvider registerDeclarationProvider setLanguageConfiguration'),
  getLanguages: async () => [...new Set([...Object.values(LANGS), ...extLangs.map(x => x.id)])], setTextDocumentLanguage: async (d, l) => { fire('close', d); d.languageId = l; fire('open', d); return d; }, match,
  onDidChangeDiagnostics: event('diags'), getDiagnostics: u => u ? diagsOf(u) : [...new Set([...colls].flatMap(c => [...c._m.keys()]))].map(k => [Uri.parse(k), diagsOf(Uri.parse(k))]), createDiagnosticCollection: collection,
  createLanguageStatusItem: (id, selector) => ({ id, selector, name: '', severity: 0, text: '', detail: '', busy: false, command: undefined, dispose() { } }),
  registerCompletionItemProvider: reg('comp'), registerCodeActionsProvider: reg('actions'), registerDefinitionProvider: reg('def'), registerImplementationProvider: reg('impl'), registerTypeDefinitionProvider: reg('type'), registerHoverProvider: reg('hover'), registerDocumentSymbolProvider: reg('symbols'), registerReferenceProvider: reg('refs'), registerRenameProvider: reg('rename'), registerDocumentFormattingEditProvider: reg('format'), registerDocumentRangeFormattingEditProvider: reg('formatRange'), registerSignatureHelpProvider: reg('sig'),
};
api.env = {
  appName: 'tx', appRoot: __dirname, appHost: 'desktop', uriScheme: 'vscode', language: /^es/.test(process.env.LANG || 'es') ? 'es' : 'en', machineId: crypto.createHash('sha256').update(os.homedir()).digest('hex'), sessionId: crypto.randomUUID(), isNewAppInstall: false, isAppPortable: false, isTelemetryEnabled: false, onDidChangeTelemetryEnabled: none, onDidChangeShell: none, remoteName: undefined, shell: process.env.SHELL || '/bin/sh', uiKind: 1, logLevel: 3, onDidChangeLogLevel: none,
  clipboard: { readText: async () => S.clip, writeText: async s => { S.clip = s; send({ t: 'clip', text: String(s) }); } }, openExternal: async u => openExternal(u), asExternalUri: async u => u,
  createTelemetryLogger: () => ({ logUsage() { }, logError() { }, dispose() { }, onDidChangeEnableStates: none, isUsageEnabled: false, isErrorsEnabled: false }),
};
api.tasks = {
  ...stub('onDidEndTask onDidStartTask onDidStartTaskProcess onDidEndTaskProcess'), registerTaskProvider: none, fetchTasks: async () => [], taskExecutions: [],
  async executeTask(t) { const e = t.execution || {}, o = e.options || {}, v = e.commandLine || [e.command || e.process, ...e.args || []].map(x => typeof x === 'object' ? quote(x.value) : quote(x)).join(' '); const env = Object.entries(o.env || {}).map(([k, x]) => k + '=' + quote(x) + ' ').join(''); createTerminal({ name: t.name, cwd: o.cwd }).sendText(env + v); return { task: t, terminate() { } }; },
};
api.extensions = { getExtension: id => { const x = exts.find(x => x.id.toLowerCase() === String(id).toLowerCase()); return x && x.pub; }, get all() { return exts.map(x => x.pub); }, allAcrossExtensionHosts: [], onDidChange: none };
api.debug = { ...stub('onDidChangeActiveDebugSession onDidStartDebugSession onDidReceiveDebugSessionCustomEvent onDidTerminateDebugSession onDidChangeBreakpoints onDidChangeActiveStackItem'), ...disp('registerDebugConfigurationProvider registerDebugAdapterDescriptorFactory registerDebugAdapterTrackerFactory'), activeDebugSession: undefined, activeDebugConsole: { append() { }, appendLine() { } }, breakpoints: [], activeStackItem: undefined, startDebugging: async () => { say('La depuración no está disponible aquí', true); return false; }, stopDebugging: async () => { }, addBreakpoints() { }, removeBreakpoints() { }, asDebugSourceUri: s => Uri.file(s.path || '') };
api.scm = { inputBox: { value: '' }, createSourceControl: () => ghost() };
api.notebooks = { ...stub('createNotebookController createRendererMessaging'), registerNotebookCellStatusBarItemProvider: none };
api.comments = stub('createCommentController'); api.tests = stub('createTestController'); api.chat = stub('createChatParticipant');
api.authentication = { getSession: async (p, s, o) => { if (o && (o.createIfNone || o.forceNewSession)) throw new Error('aquí no hay inicio de sesión para ' + p); }, getAccounts: async () => [], onDidChangeSessions: none, registerAuthenticationProvider: none };
api.lm = { onDidChangeChatModels: none, selectChatModels: async () => [], registerTool: none, tools: [], invokeTool: async () => { throw new Error('no disponible'); }, registerMcpServerDefinitionProvider: none, registerLanguageModelChatProvider: none };
function l10n(x) { const t = (m, ...a) => { let g = a.length === 1 && plainObj(a[0]) ? a[0] : a; if (typeof m === 'object') { g = m.args || []; m = m.message; } m = (x && x.bundle && typeof x.bundle[m] === 'string' ? x.bundle[m] : m); return m.replace(/\{(\w+)\}/g, (s, k) => g[k] === undefined ? s : String(g[k])); }; return { t, bundle: x && x.bundle, uri: undefined }; }
api.l10n = l10n();
// Funciones nuevas o en prueba que una extensión podría llamar: se aceptan sin efecto.
for (const k of ['window', 'workspace', 'languages', 'debug', 'tasks', 'lm', 'chat', 'scm', 'env']) api[k] = new Proxy(api[k], { get: (t, n) => n in t || typeof n !== 'string' ? t[n] : /^(register|on(Did|Will))[A-Z]/.test(n) ? none : undefined });

// ---- Carga de extensiones ----
/** Cada extensión recibe su propia copia, para saber de quién es cada cosa. */
function apiFor(x) {
  if (x.api) return x.api;
  const lang = { ...api.languages }; // el respaldo para lo desconocido se pone al final
  for (const k in lang) if (/^register/.test(k)) { const f = lang[k]; lang[k] = (sel, p, ...a) => { if (p && typeof p === 'object') owners.set(p, x.id); return f(sel, p, ...a); }; }
  const a = Object.create(null); for (const k of Object.keys(api)) a[k] = api[k];
  return x.api = Object.assign(a, { languages: new Proxy(lang, { get: (t, n) => n in t ? t[n] : api.languages[n] }), l10n: l10n(x) });
}
const whose = f => f && exts.filter(x => f.startsWith(x.path + path.sep)).sort((a, b) => b.path.length - a.path.length)[0];
const load0 = Module._load;
Module._load = function (r, parent, main) { if (r === 'vscode') { const x = whose(parent && parent.filename); return x ? apiFor(x) : api; } if (r === 'original-fs') return fs; return load0.call(this, r, parent, main); };
let esm = false;
function esmHook() {
  if (esm) return; esm = true;
  globalThis.__tx_vscode = id => { const x = exts.find(x => x.id === id); return x ? apiFor(x) : api; };
  const names = Object.keys(api).filter(k => /^\w+$/.test(k));
  const src = id => `const v=globalThis.__tx_vscode(${JSON.stringify(id)});export default v;` + names.map(n => `export const ${n}=v.${n};`).join('');
  const url = from => { let p = ''; try { p = fileURLToPath(from || ''); } catch { } const x = whose(p); return 'data:text/javascript,' + encodeURIComponent(src(x ? x.id : '')); };
  if (Module.registerHooks) Module.registerHooks({ resolve(s, c, next) { return s === 'vscode' && !(c.conditions || []).includes('require') ? { url: url(c.parentURL), shortCircuit: true } : next(s, c); } });
  else if (Module.register) {
    // Node 18 y 20: el enlace corre en otro hilo, así que lleva todo ya escrito.
    const t = exts.map(x => [pathToFileURL(x.path).href, url(pathToFileURL(x.path + path.sep + 'x').href)]);
    Module.register('data:text/javascript,' + encodeURIComponent(`const t=${JSON.stringify(t)},z=${JSON.stringify(url(''))};export async function resolve(s,c,n){if(s==='vscode'){const x=t.find(x=>(c.parentURL||'').startsWith(x[0]+'/'));return{url:x?x[1]:z,shortCircuit:true}}return n(s,c)}`), pathToFileURL(__filename));
  }
}
const titleOf = id => { const x = exts.find(x => x.id === id); return x ? x.title : id || 'extensión'; };
function scan() {
  let ds = []; try { ds = fs.readdirSync(S.dir); } catch { }
  for (const n of ds.sort()) {
    const dir = path.join(S.dir, n), file = path.join(dir, 'package.json'); if (n[0] === '.' || !fs.existsSync(file)) continue;
    const p = readJson(file); if (!p || !p.name || /\.rhai$/.test(p.main || '')) continue;
    const nls = { ...readJson(path.join(dir, 'package.nls.json'), {}), ...api.env.language === 'es' ? readJson(path.join(dir, 'package.nls.es.json'), {}) : {} };
    const tr = s => typeof s !== 'string' ? s && s.value || '' : s.replace(/^%(.+)%$/, (a, k) => { const v = nls[k]; return typeof v === 'string' ? v : v && v.message || k; });
    const c = p.contributes || {}, x = { id: `${p.publisher || 'local'}.${p.name}`, path: dir, pkg: p, title: tr(p.displayName) || p.name, tr, on: null, active: false, exports: undefined };
    if (p.l10n) for (const l of ['bundle.l10n.json', ...api.env.language === 'es' ? ['bundle.l10n.es.json'] : []]) { const b = readJson(path.join(dir, p.l10n, l)); if (b) x.bundle = { ...x.bundle, ...b }; }
    x.pub = { id: x.id, extensionUri: Uri.file(dir), extensionPath: dir, packageJSON: p, extensionKind: 2, isFromDifferentExtensionHost: false, get isActive() { return x.active; }, get exports() { return x.exports; }, activate: () => activate(x).then(() => x.exports) };
    exts.push(x);
    for (const g of [].concat(c.configuration || [])) for (const [k, v] of Object.entries(g && g.properties || {})) if (!(k in DEFAULTS) || v.default !== undefined) layers[0][k] = v.default !== undefined ? v.default : { boolean: false, string: '', number: 0, integer: 0, array: [], object: {} }[Array.isArray(v.type) ? v.type[0] : v.type] ?? null;
    for (const [k, v] of Object.entries(c.configurationDefaults || {})) layers[0][k] = k[0] === '[' ? { ...layers[0][k], ...v } : v;
    for (const l of c.languages || []) if (l.id) {
      const es = (l.extensions || []).map(e => e.toLowerCase()), ns = (l.filenames || []).map(e => e.toLowerCase()), ps = l.filenamePatterns || [];
      if (es.length || ns.length || ps.length) extLangs.push({ id: l.id, test: (n, f) => ns.includes(n) ? n : es.filter(e => n.endsWith(e)).sort((a, b) => b.length - a.length)[0] || (ps.some(q => hit(q, f)) ? n : '') });
    }
  }
}
const js = x => x.pkg.main || x.pkg.browser;
function activate(x) {
  if (x.on) return x.on;
  return x.on = (async () => {
    for (const id of x.pkg.extensionDependencies || []) { const y = exts.find(y => y.id.toLowerCase() === id.toLowerCase()); if (y) await activate(y); else if (!/^vscode\./.test(id)) say(`${x.title} necesita también la extensión ${id}`, true); }
    if (!x.pkg.main) { if (x.pkg.browser) throw new Error('solo funciona en un navegador'); x.active = true; return; }
    const t0 = Date.now(), c = context(x);
    if (x.id === 'vscode.typescript-language-features') await needTs(x);
    let f = path.resolve(x.path, x.pkg.main); if (!fs.existsSync(f) || fs.statSync(f).isDirectory()) f = ['.js', '.cjs', '.mjs', '/index.js'].map(e => f + e).find(y => fs.existsSync(y)) || f;
    const isEsm = /\.mjs$/.test(f) || x.pkg.type === 'module' && !/\.cjs$/.test(f);
    if (isEsm) esmHook();
    const m = isEsm ? await import(pathToFileURL(f).href) : require(f), go = m.activate || m.default && m.default.activate;
    x.exports = go ? await go.call(m, c) : m; x.stop = m.deactivate || m.default && m.default.deactivate; x.active = true;
    note(`${x.id} ${x.pkg.version} lista en ${Date.now() - t0} ms`);
    drawBar();
  })().catch(e => { note(`${x.id} falló al arrancar:`, e); logs.set(x.title, (logs.get(x.title) || '') + str(e) + '\n'); say(`${x.title} no pudo arrancar${parseInt(process.versions.node) < 20 ? ` (tienes Node ${process.versions.node}; prueba con una versión más nueva)` : ''}: ${one(e && e.message || e).slice(0, 160)}`, true); });
}
function store(file, secret) { const d = readJson(file, {}) || {}; const w = () => later(file, 300, () => { try { fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, JSON.stringify(d), secret ? { mode: 0o600 } : {}); } catch (e) { note(e); } }); return { get: (k, or) => k in d ? copy(d[k]) : or, keys: () => Object.keys(d), update: async (k, v) => { if (v === undefined) delete d[k]; else d[k] = v; w(); }, setKeysForSync() { } }; }
function context(x) {
  const base = path.join(S.conf, 'estado'), g = path.join(base, x.id.toLowerCase()), w = path.join(base, 'proyectos', crypto.createHash('sha1').update(S.root).digest('hex').slice(0, 12), x.id.toLowerCase()), sec = store(path.join(g, 'secretos.json'), true), se = new EventEmitter();
  for (const d of [g, w]) try { fs.mkdirSync(d, { recursive: true }); } catch { }
  return x.ctx = {
    subscriptions: [], extensionPath: x.path, extensionUri: Uri.file(x.path), asAbsolutePath: p => path.join(x.path, p), globalState: store(path.join(g, 'estado.json')), workspaceState: store(path.join(w, 'estado.json')),
    storagePath: w, storageUri: Uri.file(w), globalStoragePath: g, globalStorageUri: Uri.file(g), logPath: g, logUri: Uri.file(g), extensionMode: 1, extension: x.pub, languageModelAccessInformation: { onDidChange: none, canSendRequest: () => undefined },
    secrets: { get: async k => sec.get(k), store: async (k, v) => { await sec.update(k, v); se.fire({ key: k }); }, delete: async k => { await sec.update(k); se.fire({ key: k }); }, keys: async () => sec.keys(), onDidChange: se.event },
    environmentVariableCollection: Object.assign(Object.fromEntries('replace append prepend get forEach delete clear'.split(' ').map(k => [k, () => { }])), { persistent: false, getScoped() { return this; }, [Symbol.iterator]: () => [][Symbol.iterator]() }),
  };
}
// La de TypeScript espera encontrar el compilador que VS Code trae incluido.
async function needTs(x) {
  const to = path.join(path.dirname(x.path), 'node_modules', 'typescript');
  if (fs.existsSync(path.join(to, 'lib', 'tsserver.js'))) return;
  const own = path.join(S.root, 'node_modules', 'typescript');
  const npm = process.platform === 'win32' ? 'npm.cmd' : 'npm';
  say('Descargando TypeScript, solo esta vez…');
  const ok = await new Promise(f => { const c = cp.spawn(npm, ['install', '--prefix', path.dirname(x.path), '--no-save', '--no-audit', '--no-fund', '--ignore-scripts', 'typescript@5'], { stdio: ['ignore', 'pipe', 'pipe'], shell: process.platform === 'win32' }); c.stdout.on('data', b => log('npm', b)); c.stderr.on('data', b => log('npm', b)); c.on('error', e => { note(e); f(false); }); c.on('exit', n => f(n === 0)); });
  if (ok) return say('TypeScript listo');
  if (fs.existsSync(path.join(own, 'lib', 'tsserver.js'))) { fs.mkdirSync(path.dirname(to), { recursive: true }); fs.symlinkSync(own, to, 'junction'); return; }
  throw new Error('no pude descargar TypeScript con npm');
}
const evs = x => { const c = x.pkg.contributes || {}; return [...x.pkg.activationEvents || [], ...(c.commands || []).map(y => 'onCommand:' + y.command), ...(x.pkg.engines ? (c.languages || []).map(y => 'onLanguage:' + y.id) : [])]; };
async function activateFor(e) {
  if (!S.trusted) return;
  await Promise.all(exts.filter(x => js(x) && !x.on && evs(x).some(y => y === e || y === '*' || y === 'onLanguage' && e.startsWith('onLanguage:'))).map(activate));
}
async function startup() {
  for (const x of exts.filter(js)) {
    const es = evs(x); if (x.on) continue;
    if (es.includes('*') || es.includes('onStartupFinished')) { await activate(x); continue; }
    const pats = es.filter(y => y.startsWith('workspaceContains:')).map(y => y.slice(18));
    if (pats.some(p => !/[*?{[]/.test(p) && fs.existsSync(path.join(S.root, p)))) { await activate(x); continue; }
    const gs = pats.filter(p => /[*?{[]/.test(p)).map(glob); let n = 20000, yes = false;
    if (gs.length) walk(S.root, p => { const r = slash(path.relative(S.root, p)); if (gs.some(g => g.test(r))) { yes = true; return false; } return --n > 0; }, 20000);
    if (yes) await activate(x);
  }
}
function commandList() {
  const out = [];
  for (const x of exts) {
    if (!js(x)) continue;
    const c = x.pkg.contributes || {}, hide = new Set(((c.menus || {}).commandPalette || []).filter(m => m.when === 'false').map(m => m.command));
    for (const k of c.commands || []) if (!hide.has(k.command)) { const cat = x.tr(k.category); out.push({ id: k.command, title: one((cat ? cat + ': ' : '') + x.tr(k.title)) }); }
  }
  return out;
}

// ---- Confianza: una carpeta ajena puede traer código que las extensiones ejecutan ----
const trustFile = () => path.join(S.conf, 'confianza.json');
const inside = (p, d) => { const r = path.relative(d, p); return !r.startsWith('..') && !path.isAbsolute(r); };
const isTrusted = () => (readJson(trustFile(), []) || []).some(d => inside(S.root, d));
async function trustAsk() {
  if (S.trusted) return say('Ya confías en esta carpeta');
  const up = path.dirname(S.root), home = os.homedir();
  const os_ = [{ label: 'Ahora no', detail: 'las extensiones de JavaScript siguen en pausa' }, { label: 'Confiar en esta carpeta', detail: S.root, d: S.root }];
  if (up !== S.root && up !== home && inside(up, home)) os_.push({ label: 'Confiar en todo lo que hay en ' + path.basename(up), detail: up, d: up });
  const n = await pick('¿Confías en los archivos de esta carpeta? Las extensiones pueden ejecutar código que venga en ella', os_);
  if (!(n > 0)) return;
  const v = (readJson(trustFile(), []) || []).concat(os_[n].d); fs.mkdirSync(S.conf, { recursive: true }); fs.writeFileSync(trustFile(), JSON.stringify(v, null, 2));
  send({ t: 'status', text: lastBar = '' }); S.trusted = true; loadConf(); await begin();
}
async function begin() {
  send({ t: 'ready', commands: commandList() });
  for (const d of docs.values()) await activateFor('onLanguage:' + d.languageId);
  await startup();
}

// ---- Mensajes del editor ----
function diffChange(d, text) {
  const a = d._t; let s = 0; const n = Math.min(a.length, text.length);
  while (s < n && a.charCodeAt(s) === text.charCodeAt(s)) s++;
  if (s && s < n && (a.charCodeAt(s - 1) & 0xFC00) === 0xD800) s--;
  let e = 0; while (e < n - s && a.charCodeAt(a.length - 1 - e) === text.charCodeAt(text.length - 1 - e)) e++;
  if (e && (a.charCodeAt(a.length - e) & 0xFC00) === 0xDC00) e--;
  return { range: new Range(d.positionAt(s), d.positionAt(a.length - e)), rangeOffset: s, rangeLength: a.length - e - s, text: text.slice(s, text.length - e) };
}
const on = {
  init(m) {
    Object.assign(S, { root: m.root, dir: m.dir, conf: m.conf, dark: m.dark !== false });
    try { process.chdir(S.root); } catch { }
    scan(); folders = null; S.trusted = isTrusted(); loadConf();
    if (!exts.some(js)) return send({ t: 'ready', commands: [] });
    if (S.trusted) return begin();
    send({ t: 'ready', commands: [] }); send({ t: 'status', text: lastBar = 'en pausa: Alt+M' });
    send({ t: 'msg', text: 'Carpeta nueva: Alt+M para decidir si las extensiones de JavaScript pueden correr aquí', err: false });
    pending = { ok() { }, go: trustAsk };
  },
  open(m) {
    const u = Uri.file(m.path); virt.delete(u.toString());
    const d = new Doc(u, m.text, undefined, m.v); docs.set(d.fileName, d);
    Object.assign(editorOf(d)._opt, { tabSize: m.tab || 4, indentSize: m.tab || 4, insertSpaces: !m.tabs });
    fire('tabs', { opened: [{ input: new api.TabInputText(u), label: path.basename(m.path), isActive: false }], closed: [], changed: [] });
    fire('open', d); if (diagsOf(u).length) sendDiag(u);
    return activateFor('onLanguage:' + d.languageId);
  },
  change(m) { const d = docs.get(m.path); if (!d) return; comp && m.keep === false && (comp = null); const was = d.isDirty; d.isDirty = !!m.dirty; if (d._t === m.text) { d.version = m.v; if (was !== d.isDirty) fire('change', { document: d, contentChanges: [], reason: undefined }); return; } const c = diffChange(d, m.text); d._set(m.text); d.version = m.v; fire('change', { document: d, contentChanges: [c], reason: undefined }); },
  close(m) { const d = docs.get(m.path); if (!d) return; docs.delete(m.path); d.isClosed = true; fire('tabs', { opened: [], closed: [{ input: new api.TabInputText(d.uri), label: path.basename(m.path) }], changed: [] }); fire('close', d); editors.delete(d); if (S.active === m.path) { S.active = null; fire('active', undefined); fire('visible', []); } },
  save: m => onSaved(m.path),
  active(m) {
    const d = docs.get(m.path), moved = S.active !== m.path; S.active = d ? m.path : null;
    if (!d) { if (moved) { fire('active', undefined); fire('visible', []); } return; }
    const e = editorOf(d), s = new Selection(d._pos(m.l0, m.c0), d._pos(m.l, m.c)), same = s.isEqual(e.selection) && s.active.isEqual(e.selection.active); e._sel(s);
    if (moved) { fire('active', e); fire('visible', [e]); fire('tabs', { opened: [], closed: [], changed: [{ input: new api.TabInputText(d.uri), label: path.basename(m.path), isActive: true }] }); }
    if (!same) { fire('sel', { textEditor: e, selections: [s], kind: 1 }); if (sigOn || m.typed) signature(); }
  },
  complete, took, cmd: m => run(m.id), do: m => ops[m.what] && ops[m.what](),
  reply(m) { const f = waits.get(m.rid); waits.delete(m.rid); if (f) f(m.value); },
  theme(m) { S.dark = m.dark; fire('theme', { kind: m.dark ? 2 : 1 }); },
};
let buf = '';
function listen(input) {
input.setEncoding('utf8');
input.on('data', s => {
  buf += s; let i;
  while ((i = buf.indexOf('\n')) >= 0) {
    const l = buf.slice(0, i); buf = buf.slice(i + 1); let m; try { m = JSON.parse(l); } catch { continue; }
    if (!on[m.t]) continue;
    (async () => on[m.t](m))().catch(e => { note(e); if (m.t === 'cmd' || m.t === 'do') say(one(e && e.message || e).slice(0, 200), true); });
  }
});
input.on('end', async () => { await within(Promise.all(exts.filter(x => x.active).map(x => quiet(async () => { if (x.stop) await x.stop(); for (const s of x.ctx ? x.ctx.subscriptions : []) if (s && s.dispose) s.dispose(); }))), 1500); realExit(0); });
input.on('error', note);
}
// Una extensión atascada en un ciclo no deja atender el cierre de arriba. Este vigilante
// va en otro hilo: si el editor ya no está, termina el proceso.
new (require('worker_threads').Worker)(`const p = process.ppid; setInterval(() => { if (process.ppid !== p) setTimeout(() => process.kill(process.pid, 'SIGKILL'), 2500); }, 2000);`, { eval: true, execArgv: [] }).unref();
if (process.argv[2] === '--enchufe') {
  // txb no puede escribir y leer a la vez en un mismo proceso hijo: escribe por un
  // enchufe local, en una carpeta que solo puede abrir esta cuenta.
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'tx-')), at = path.join(dir, 'e');
  const clean = () => { try { fs.rmSync(dir, { recursive: true, force: true }); } catch { } };
  process.on('exit', clean);
  const srv = require('net').createServer({ allowHalfOpen: true }, c => { srv.close(); clean(); listen(c); });
  srv.listen(at, () => send({ t: 'oye', path: at }));
  // Si el editor se cerró antes de conectarse, no hay por qué quedarse.
  setTimeout(() => { if (srv.listening) realExit(0); }, 20000).unref();
} else listen(process.stdin);
