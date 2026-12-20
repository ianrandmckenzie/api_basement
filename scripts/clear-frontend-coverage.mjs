import fs from 'node:fs';

fs.rmSync('target/frontend-coverage', { recursive: true, force: true });
