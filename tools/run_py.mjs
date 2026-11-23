// Runs a Python script with whichever Python command exists (Windows: py / python; Linux/macOS: python3).
import { spawnSync } from "node:child_process";
const args = process.argv.slice(2);
for (const cmd of [["python3"], ["python"], ["py", "-3"]]) {
  const r = spawnSync(cmd[0], [...cmd.slice(1), ...args], { stdio: "inherit", shell: false });
  if (r.error && r.error.code === "ENOENT") continue;
  process.exit(r.status ?? 1);
}
console.error("Python 3 not found. Install it from https://www.python.org/downloads/ and tick 'Add python.exe to PATH'.");
process.exit(1);
