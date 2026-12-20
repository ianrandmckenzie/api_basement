import fs from 'node:fs';
import path from 'node:path';

const frontendRoot = 'src-tauri/frontend-dist';
const rawDirectory = 'target/frontend-coverage/raw';
const reportDirectory = process.env.FRONTEND_COVERAGE_DIR || 'target/frontend-coverage';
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

function lineNumberForOffset(model, offset) {
  let low = 0;
  let high = model.offsets.length - 1;
  while (low <= high) {
    const middle = Math.floor((low + high) / 2);
    if (model.offsets[middle] <= offset) {
      low = middle + 1;
    } else {
      high = middle - 1;
    }
  }
  return Math.max(1, high + 1);
}

function coverageByLine(model) {
  return Array.from({ length: model.lineCount }, (_, line) => ({
    line: line + 1,
    count: lineIsCovered(model, line) ? 1 : 0,
  })).filter(({ line }) => {
    const start = model.offsets[line - 1] ?? 0;
    const end = model.offsets[line] ?? model.source.length;
    return /\S/.test(model.source.slice(start, end));
  });
}

function coverageFunctions(model) {
  const functions = model.scripts.flatMap((script) => script.functions);
  const names = new Map();
  for (const fn of functions) {
    const rootRange = fn.ranges[0];
    if (!rootRange) continue;
    const name = fn.functionName || `<anonymous:${lineNumberForOffset(model, rootRange.startOffset)}>`;
    const key = `${name}:${lineNumberForOffset(model, rootRange.startOffset)}`;
    const existing = names.get(key);
    names.set(key, {
      name,
      line: lineNumberForOffset(model, rootRange.startOffset),
      count: (existing?.count || 0) + rootRange.count,
    });
  }
  return [...names.values()];
}

function coverageBranches(model) {
  const branches = new Map();
  for (const script of model.scripts) {
    for (const fn of script.functions) {
      fn.ranges.slice(1).forEach((range, index) => {
        const line = lineNumberForOffset(model, range.startOffset);
        const key = `${line}:${fn.functionName}:${index}`;
        const existing = branches.get(key);
        branches.set(key, {
          line,
          block: fn.functionName || '<anonymous>',
          branch: index,
          count: Math.max(existing?.count || 0, range.count),
        });
      });
    }
  }
  return [...branches.values()];
}

const lcovRecords = sourceModels.map((model) => {
  const lines = coverageByLine(model);
  const functions = coverageFunctions(model);
  const branches = coverageBranches(model);
  const sourcePath = path.join(frontendRoot, model.relativePath);
  return [
    'TN:',
    `SF:${sourcePath}`,
    ...functions.map((fn) => `FN:${fn.line},${fn.name}`),
    ...functions.map((fn) => `FNDA:${fn.count},${fn.name}`),
    `FNF:${functions.length}`,
    `FNH:${functions.filter((fn) => fn.count > 0).length}`,
    ...branches.map((branch) =>
      `BRDA:${branch.line},${branch.block.replaceAll('\n', ' ')},${branch.branch},${branch.count || '-'}`
    ),
    `BRF:${branches.length}`,
    `BRH:${branches.filter((branch) => branch.count > 0).length}`,
    ...lines.map((line) => `DA:${line.line},${line.count}`),
    `LF:${lines.length}`,
    `LH:${lines.filter((line) => line.count > 0).length}`,
    'end_of_record',
  ].join('\n');
});

const frontendFunctionStats = lcovRecords.reduce((stats, record) => {
  const found = record.match(/FNF:(\d+)\nFNH:(\d+)/);
  if (!found) return stats;
  stats.total += Number(found[1]);
  stats.covered += Number(found[2]);
  return stats;
}, { covered: 0, total: 0 });
const frontendBranchStats = lcovRecords.reduce((stats, record) => {
  const found = record.match(/BRF:(\d+)\nBRH:(\d+)/);
  if (!found) return stats;
  stats.total += Number(found[1]);
  stats.covered += Number(found[2]);
  return stats;
}, { covered: 0, total: 0 });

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
  coveredFunctions: frontendFunctionStats.covered,
  totalFunctions: frontendFunctionStats.total,
  functionCoverage: frontendFunctionStats.total
    ? Number(((frontendFunctionStats.covered / frontendFunctionStats.total) * 100).toFixed(2))
    : 0,
  coveredBranches: frontendBranchStats.covered,
  totalBranches: frontendBranchStats.total,
  branchCoverage: frontendBranchStats.total
    ? Number(((frontendBranchStats.covered / frontendBranchStats.total) * 100).toFixed(2))
    : 0,
  criticalCoveredLines,
  criticalLines,
  criticalLineCoverage: Number(criticalPercentage),
  fileStats,
  criticalFunctionStats,
  tests: fs.readdirSync(rawDirectory).filter((file) => file.endsWith('.json')).length,
};

const lcovDirectory = path.join(reportDirectory, 'lcov');
const htmlDirectory = path.join(reportDirectory, 'html', 'frontend');
fs.mkdirSync(lcovDirectory, { recursive: true });
fs.mkdirSync(htmlDirectory, { recursive: true });
fs.writeFileSync(path.join(reportDirectory, 'summary.json'), `${JSON.stringify(summary, null, 2)}\n`);
fs.writeFileSync(path.join(lcovDirectory, 'frontend.info'), `${lcovRecords.join('\n')}\n`);

const sourceRows = fileStats.map((file) => `
  <tr>
    <td>${file.source}</td>
    <td>${file.coveredLines}</td>
    <td>${file.totalLines}</td>
    <td>${file.lineCoverage}%</td>
  </tr>`).join('');
fs.writeFileSync(path.join(htmlDirectory, 'index.html'), `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>Frontend coverage</title>
  <style>
    body { font-family: ui-sans-serif, system-ui; margin: 2rem; color: #172033; }
    table { border-collapse: collapse; width: 100%; }
    th, td { border: 1px solid #d7deea; padding: .65rem; text-align: left; }
    th { background: #eef3fa; }
  </style>
</head>
<body>
  <h1>Frontend coverage</h1>
  <p>Critical line coverage: <strong>${criticalPercentage}%</strong></p>
  <p>Line: ${percentage}% · Function: ${summary.functionCoverage}% · Branch: ${summary.branchCoverage}%</p>
  <table>
    <thead><tr><th>Source</th><th>Covered lines</th><th>Total lines</th><th>Coverage</th></tr></thead>
    <tbody>${sourceRows}</tbody>
  </table>
</body>
</html>`);
console.log(`Frontend critical flow line coverage: ${criticalPercentage}% (${criticalCoveredLines}/${criticalLines})`);
console.log(`Frontend line coverage: ${percentage}% (${coveredLines}/${totalLines})`);
console.log(`Frontend function coverage: ${summary.functionCoverage}% (${frontendFunctionStats.covered}/${frontendFunctionStats.total})`);
console.log(`Frontend branch coverage: ${summary.branchCoverage}% (${frontendBranchStats.covered}/${frontendBranchStats.total})`);
