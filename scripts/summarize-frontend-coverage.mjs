import fs from 'node:fs';
import path from 'node:path';

const frontendRoot = 'src-tauri/frontend-dist';
const rawDirectory = 'target/frontend-coverage/raw';
const sourceFiles = [
  ...fs.readdirSync(path.join(frontendRoot, 'js'))
    .filter((file) => file.endsWith('.js'))
    .sort()
    .map((file) => `js/${file}`),
  'app.js',
];
const entries = fs.readdirSync(rawDirectory)
  .filter((file) => file.endsWith('.json'))
  .flatMap((file) => JSON.parse(fs.readFileSync(path.join(rawDirectory, file), 'utf8')));

const sourceModels = sourceFiles.map((relativePath) => {
  const source = fs.readFileSync(path.join(frontendRoot, relativePath), 'utf8');
  const offsets = [0];
  for (let index = 0; index < source.length; index += 1) {
    if (source[index] === '\n') offsets.push(index + 1);
  }
  return {
    relativePath,
    url: `http://127.0.0.1:4173/${relativePath}`,
    source,
    offsets,
    lineCount: source.split('\n').length,
    scripts: entries.filter((entry) => entry.url === `http://127.0.0.1:4173/${relativePath}`),
  };
});

function lineIsCovered(model, line) {
  const start = model.offsets[line] ?? 0;
  const end = model.offsets[line + 1] ?? model.source.length;
  const candidates = [];
  for (let offset = start; offset < end; offset += 1) {
    if (/\S/.test(model.source[offset] ?? '')) candidates.push(offset);
  }

  return candidates.some((offset) => model.scripts.some((script) => {
    const matching = script.functions
      .flatMap((fn) => fn.ranges)
      .filter((range) => range.startOffset <= offset && range.endOffset > offset)
      .sort((left, right) =>
        (left.endOffset - left.startOffset) - (right.endOffset - right.startOffset)
      );
    return matching[0]?.count > 0;
  }));
}

const criticalFunctions = [
  'extractSchemaProposals',
  'highlightValidationField',
  'setActiveView',
  'renderTunnelingSection',
  'renderCustomEndpointsSection',
  'renderSimpleDataSchemasSection',
  'renderSimpleCloudConfigSection',
  'renderPairingSection',
  'renderAiAssistantSection',
  'renderDedicatedPairingView',
  'renderDedicatedAiView',
  'renderSettingsView',
  'renderExplorer',
  'refreshDashboard',
  'openNewRecord',
  'saveRecord',
  'deleteRecord',
];

const criticalFunctionStats = criticalFunctions.flatMap((name) => {
  for (const model of sourceModels) {
    const starts = [...model.source.matchAll(/^(?:async )?function ([A-Za-z0-9_]+)\(/gm)]
      .map((match) => ({ name: match[1], start: match.index }));
    const startIndex = starts.findIndex((item) => item.name === name);
    if (startIndex < 0) continue;

    const functionStart = starts[startIndex].start;
    const functionEnd = starts[startIndex + 1]?.start ?? model.source.length;
    const lines = model.offsets
      .map((offset, lineIndex) => ({
        offset,
        end: model.offsets[lineIndex + 1] ?? model.source.length,
        lineIndex,
      }))
      .filter(({ offset, end }) =>
        offset < functionEnd
        && end > functionStart
        && /\S/.test(model.source.slice(offset, end))
      );
    const coveredLines = lines.filter(({ lineIndex }) => lineIsCovered(model, lineIndex)).length;
    return [{
      name,
      source: model.relativePath,
      coveredLines,
      totalLines: lines.length,
      lineCoverage: Number(((coveredLines / lines.length) * 100).toFixed(2)),
    }];
  }
  return [];
});

let coveredLines = 0;
let totalLines = 0;
const fileStats = sourceModels.map((model) => {
  const fileCoveredLines = Array.from(
    { length: model.lineCount },
    (_, line) => ({ line, covered: lineIsCovered(model, line) })
  ).filter(({ line, covered }) => {
    const start = model.offsets[line] ?? 0;
    const end = model.offsets[line + 1] ?? model.source.length;
    return covered && /\S/.test(model.source.slice(start, end));
  }).length;
  coveredLines += fileCoveredLines;
  const executableLines = model.offsets.filter((offset, line) => {
    const end = model.offsets[line + 1] ?? model.source.length;
    return /\S/.test(model.source.slice(offset, end));
  }).length;
  totalLines += executableLines;
  return {
    source: model.relativePath,
    coveredLines: fileCoveredLines,
    totalLines: executableLines,
    lineCoverage: Number(((fileCoveredLines / executableLines) * 100).toFixed(2)),
  };
});

const criticalCoveredLines = criticalFunctionStats.reduce(
  (total, item) => total + item.coveredLines,
  0
);
const criticalLines = criticalFunctionStats.reduce(
  (total, item) => total + item.totalLines,
  0
);
const percentage = ((coveredLines / totalLines) * 100).toFixed(2);
const criticalPercentage = ((criticalCoveredLines / criticalLines) * 100).toFixed(2);
const summary = {
  source: `${frontendRoot}/{app.js,js/*.js}`,
  coveredLines,
  totalLines,
  lineCoverage: Number(percentage),
  criticalCoveredLines,
  criticalLines,
  criticalLineCoverage: Number(criticalPercentage),
  fileStats,
  criticalFunctionStats,
  tests: fs.readdirSync(rawDirectory).filter((file) => file.endsWith('.json')).length,
};

fs.mkdirSync('target/frontend-coverage', { recursive: true });
fs.writeFileSync('target/frontend-coverage/summary.json', `${JSON.stringify(summary, null, 2)}\n`);
console.log(`Frontend critical flow line coverage: ${criticalPercentage}% (${criticalCoveredLines}/${criticalLines})`);
console.log(`Frontend line coverage: ${percentage}% (${coveredLines}/${totalLines})`);
