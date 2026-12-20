import fs from 'node:fs';
import path from 'node:path';

const rawDirectory = 'target/frontend-coverage/raw';
const entries = fs.readdirSync(rawDirectory)
  .filter((file) => file.endsWith('.json'))
  .flatMap((file) => JSON.parse(fs.readFileSync(path.join(rawDirectory, file), 'utf8')));

const scripts = entries.filter((entry) => entry.url === 'http://127.0.0.1:4173/app.js');
const source = fs.readFileSync('src-tauri/frontend-dist/app.js', 'utf8');
const lineCount = source.split('\n').length;
const offsets = [0];
for (let index = 0; index < source.length; index += 1) {
  if (source[index] === '\n') offsets.push(index + 1);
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

const functionStarts = [...source.matchAll(/^(?:async )?function ([A-Za-z0-9_]+)\(/gm)]
  .map((match) => ({ name: match[1], start: match.index }));

const criticalOffsets = criticalFunctions.flatMap((name) => {
  const startIndex = functionStarts.findIndex((item) => item.name === name);
  if (startIndex < 0) return [];
  const start = functionStarts[startIndex].start;
  const end = name === 'deleteRecord'
    ? source.indexOf('\nnavDashboardButton.addEventListener', start)
    : functionStarts[startIndex + 1]?.start ?? source.length;
  return [[start, end]];
});

const criticalFunctionStats = criticalFunctions.map((name) => {
  const startIndex = functionStarts.findIndex((item) => item.name === name);
  if (startIndex < 0) return null;
  const functionStart = functionStarts[startIndex].start;
  const functionEnd = name === 'deleteRecord'
    ? source.indexOf('\nnavDashboardButton.addEventListener', functionStart)
    : functionStarts[startIndex + 1]?.start ?? source.length;
  const lines = offsets
    .map((offset, lineIndex) => ({ offset, end: offsets[lineIndex + 1] ?? source.length, lineIndex }))
    .filter(({ offset, end }) => offset < functionEnd && end > functionStart);
  const covered = lines.filter(({ lineIndex }) => lineIsCovered(lineIndex));
  return {
    name,
    coveredLines: covered.length,
    totalLines: lines.length,
    lineCoverage: Number(((covered.length / lines.length) * 100).toFixed(2)),
  };
}).filter(Boolean);

function lineIsCovered(line) {
  const start = offsets[line] ?? 0;
  const end = offsets[line + 1] ?? source.length;
  const candidates = [];
  for (let offset = start; offset < end; offset += 1) {
    if (/\S/.test(source[offset] ?? '')) candidates.push(offset);
  }
  return candidates.some((offset) => scripts.some((script) => {
    const matching = script.functions
      .flatMap((fn) => fn.ranges)
      .filter((range) => range.startOffset <= offset && range.endOffset > offset)
      .sort((left, right) => {
        const leftWidth = left.endOffset - left.startOffset;
        const rightWidth = right.endOffset - right.startOffset;
        return leftWidth - rightWidth;
      });
    return matching[0]?.count > 0;
  }));
}

let coveredLines = 0;
let criticalLines = 0;
let criticalCoveredLines = 0;
const uncoveredCriticalLines = [];
for (let line = 0; line < lineCount; line += 1) {
  const start = offsets[line] ?? 0;
  const end = offsets[line + 1] ?? source.length;
  const covered = lineIsCovered(line);
  if (covered) {
    coveredLines += 1;
  }
  const isCritical = criticalOffsets.some(([functionStart, functionEnd]) =>
    start < functionEnd && end > functionStart
  );
  if (isCritical) {
    criticalLines += 1;
    if (covered) {
      criticalCoveredLines += 1;
    } else {
      uncoveredCriticalLines.push(line + 1);
    }
  }
}

const uncoveredCriticalRanges = uncoveredCriticalLines.reduce((ranges, line) => {
  const previous = ranges.at(-1);
  if (previous && line === previous[1] + 1) {
    previous[1] = line;
  } else {
    ranges.push([line, line]);
  }
  return ranges;
}, []);

const percentage = ((coveredLines / lineCount) * 100).toFixed(2);
const criticalPercentage = ((criticalCoveredLines / criticalLines) * 100).toFixed(2);
const summary = {
  source: 'src-tauri/frontend-dist/app.js',
  coveredLines,
  totalLines: lineCount,
  lineCoverage: Number(percentage),
  criticalCoveredLines,
  criticalLines,
  criticalLineCoverage: Number(criticalPercentage),
  criticalFunctionStats,
  uncoveredCriticalRanges,
  tests: fs.readdirSync(rawDirectory).filter((file) => file.endsWith('.json')).length,
};

fs.mkdirSync('target/frontend-coverage', { recursive: true });
fs.writeFileSync('target/frontend-coverage/summary.json', `${JSON.stringify(summary, null, 2)}\n`);
console.log(`Frontend critical flow line coverage: ${criticalPercentage}% (${criticalCoveredLines}/${criticalLines})`);
console.log(`Frontend app.js line coverage: ${percentage}% (${coveredLines}/${lineCount})`);
