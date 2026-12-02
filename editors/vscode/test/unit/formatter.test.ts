import { strict as assert } from "node:assert";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { promises as fs } from "node:fs";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import * as os from "node:os";
import * as path from "node:path";
import { after, before, describe, it } from "node:test";
import { deflateRawSync, gunzipSync } from "node:zlib";

import {
  downloadFormatter,
  formatterAsset,
  formatterOf,
  installedProgram,
  tarMember,
  verifiedProgram,
  zipFileNamed,
  type FormatterAsset,
} from "../../src/formatter";
import { ChecksumMismatch } from "../../src/release";

/** A `.tar.gz` of `files` (relative paths), made by the system's `tar`. */
async function tarGz(files: Record<string, string>): Promise<Buffer> {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), "kotlin-analyzer-tar-"));
  for (const [name, text] of Object.entries(files)) {
    await fs.mkdir(path.dirname(path.join(root, name)), { recursive: true });
    await fs.writeFile(path.join(root, name), text, { mode: 0o755 });
  }
  const archive = execFileSync("tar", ["-czf", "-", "-C", root, ...Object.keys(files)]);
  await fs.rm(root, { recursive: true, force: true });
  return archive;
}

function sha256(bytes: Buffer): string {
  return createHash("sha256").update(bytes).digest("hex");
}

describe("formatterOf", () => {
  it("picks ktrs unless the setting says ktfmt or off", () => {
    assert.equal(formatterOf(undefined), "ktrs");
    assert.equal(formatterOf("ktfmt"), "ktfmt");
    assert.equal(formatterOf("prettier"), "ktrs");
    assert.equal(formatterOf("off"), undefined);
  });
});

describe("formatterAsset", () => {
  it("is ktrs's release archive, musl on Linux", () => {
    const asset = formatterAsset("ktrs", "linux", "arm64");
    assert.equal(
      asset?.url,
      "https://github.com/Hexay/ktrs/releases/download/v0.5.3/ktrs-v0.5.3-aarch64-unknown-linux-musl.tar.gz",
    );
    assert.deepEqual(asset?.packaging, { kind: "tar.gz", member: "ktrs-v0.5.3-aarch64-unknown-linux-musl/ktrs" });
    assert.equal(
      installedProgram("/storage", asset!),
      path.join("/storage", "formatters", "ktrs-0.5.3", "ktrs"),
    );
  });

  it("is ktfmt's native build where there is one and its jar elsewhere", () => {
    const native = formatterAsset("ktfmt", "darwin", "arm64");
    assert.equal(
      native?.url,
      "https://github.com/facebook/ktfmt/releases/download/v0.65/ktfmt-macos-aarch64-0.65.tar.gz",
    );
    const jar = formatterAsset("ktfmt", "darwin", "x64");
    assert.deepEqual(jar?.packaging, { kind: "jar" });
    assert.equal(
      installedProgram("/storage", jar!),
      path.join("/storage", "formatters", "ktfmt-0.65", "ktfmt-0.65-with-dependencies.jar"),
    );
    assert.equal(formatterAsset("ktrs", "freebsd", "x64"), undefined);
  });

  it("is each formatter's Windows zip, and ktfmt's jar on Windows on ARM", () => {
    const ktrs = formatterAsset("ktrs", "win32", "x64");
    assert.equal(
      ktrs?.url,
      "https://github.com/Hexay/ktrs/releases/download/v0.5.3/ktrs-v0.5.3-x86_64-pc-windows-msvc.zip",
    );
    assert.equal(ktrs?.sha256, "6a252504bb146dda688b10058ce64ce98931e3c23e79a1e87e58c9fb119ebbb9");
    assert.deepEqual(ktrs?.packaging, { kind: "zip", program: "ktrs.exe" });
    assert.equal(installedProgram("/storage", ktrs!), path.join("/storage", "formatters", "ktrs-0.5.3", "ktrs.exe"));
    assert.equal(formatterAsset("ktrs", "win32", "arm64")?.sha256, "119c241e28215e06933b600d2da915aec40e8fed41f6a77b2d86b818db2cd1f2");
    const ktfmt = formatterAsset("ktfmt", "win32", "x64");
    assert.equal(ktfmt?.url, "https://github.com/facebook/ktfmt/releases/download/v0.65/ktfmt-windows-x86_64-0.65.zip");
    assert.deepEqual(ktfmt?.packaging, { kind: "zip", program: "ktfmt.exe" });
    assert.deepEqual(formatterAsset("ktfmt", "win32", "arm64")?.packaging, { kind: "jar" });
  });
});

/** A zip of `files`: each stored or deflated, as `deflated` says. */
function zip(files: Array<{ name: string; text: string; deflated: boolean }>): Buffer {
  const locals: Buffer[] = [];
  const centrals: Buffer[] = [];
  let offset = 0;
  for (const file of files) {
    const name = Buffer.from(file.name, "utf8");
    const raw = Buffer.from(file.text, "utf8");
    const data = file.deflated ? deflateRawSync(raw) : raw;
    const method = file.deflated ? 8 : 0;
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(method, 8);
    local.writeUInt32LE(data.length, 18);
    local.writeUInt32LE(raw.length, 22);
    local.writeUInt16LE(name.length, 26);
    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(method, 10);
    central.writeUInt32LE(data.length, 20);
    central.writeUInt32LE(raw.length, 24);
    central.writeUInt16LE(name.length, 28);
    central.writeUInt32LE(offset, 42);
    locals.push(local, name, data);
    centrals.push(central, name);
    offset += local.length + name.length + data.length;
  }
  const directory = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(files.length, 8);
  end.writeUInt16LE(files.length, 10);
  end.writeUInt32LE(directory.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, directory, end]);
}

describe("zipFileNamed", () => {
  it("finds the program by its name in any directory, stored or deflated", () => {
    const archive = zip([
      { name: "ktrs-v0.5.3-x86_64-pc-windows-msvc/README.md", text: "read me", deflated: false },
      { name: "ktrs-v0.5.3-x86_64-pc-windows-msvc/ktrs.exe", text: "MZ the program", deflated: true },
      { name: "other/not-ktrs.exe", text: "decoy", deflated: false },
    ]);
    assert.equal(zipFileNamed(archive, "ktrs.exe")?.toString("utf8"), "MZ the program");
    assert.equal(zipFileNamed(archive, "README.md")?.toString("utf8"), "read me");
    assert.equal(zipFileNamed(archive, "ktfmt.exe"), undefined);
    assert.equal(zipFileNamed(Buffer.from("not a zip"), "ktrs.exe"), undefined);
  });

  it("is what a checked Windows download gives", () => {
    const archive = zip([{ name: "ktrs-v0.5.3-x86_64-pc-windows-msvc/ktrs.exe", text: "MZ", deflated: true }]);
    const asset: FormatterAsset = {
      ...formatterAsset("ktrs", "win32", "x64")!,
      sha256: createHash("sha256").update(archive).digest("hex"),
    };
    assert.equal(verifiedProgram(asset, archive).toString("utf8"), "MZ");
  });
});

/** A tar record: a header of `type` named `name` (its ustar fields), then `data`. */
function tarRecord(name: string, type: string, data: string, prefix = ""): Buffer {
  const header = Buffer.alloc(512);
  header.write(name, 0, 100, "utf8");
  header.write(Buffer.byteLength(data).toString(8).padStart(11, "0"), 124, "ascii");
  header.write(type, 156, "ascii");
  header.write("ustar\0", 257, "ascii");
  header.write(prefix, 345, 155, "utf8");
  const body = Buffer.alloc(Math.ceil(Buffer.byteLength(data) / 512) * 512);
  body.write(data, "utf8");
  return Buffer.concat([header, body]);
}

/** A pax record, `<length> path=<value>\n`, its length counting itself. */
function paxPathRecord(value: string): string {
  const rest = ` path=${value}\n`;
  let length = Buffer.byteLength(rest) + 1;
  while (`${length}`.length + Buffer.byteLength(rest) !== length) {
    length += 1;
  }
  return `${length}${rest}`;
}

describe("tarMember", () => {
  const long = `${"directory-".repeat(12)}/ktrs`;

  it("finds a file by its whole path", async () => {
    const archive = gunzipSync(
      await tarGz({ "ktrs-v0.5.3/README.md": "readme", "ktrs-v0.5.3/ktrs": "the program" }),
    );
    assert.equal(tarMember(archive, "ktrs-v0.5.3/ktrs")?.toString(), "the program");
    assert.equal(tarMember(archive, "ktrs-v0.5.3/ktfmt"), undefined);
  });

  it("reads a long name as ustar's prefix, GNU tar's long link or pax's path writes it", () => {
    const end = Buffer.alloc(1024);
    const ustar = Buffer.concat([
      tarRecord("ktrs", "0", "decoy"),
      tarRecord("ktrs", "0", "deep", "directory-".repeat(12)),
      end,
    ]);
    const gnu = Buffer.concat([
      tarRecord("././@LongLink", "L", `${long}\0`),
      tarRecord(long.slice(0, 100), "0", "deep"),
      end,
    ]);
    const pax = Buffer.concat([
      tarRecord("PaxHeaders/ktrs", "x", paxPathRecord(long)),
      tarRecord(long.slice(0, 100), "0", "deep"),
      tarRecord("ktrs", "0", "after"),
      end,
    ]);
    assert.equal(tarMember(ustar, long)?.toString(), "deep");
    assert.equal(tarMember(gnu, long)?.toString(), "deep");
    assert.equal(tarMember(pax, long)?.toString(), "deep");
    // A long name is the next header's only.
    assert.equal(tarMember(pax, "ktrs")?.toString(), "after");
    assert.equal(tarMember(gnu, long.slice(0, 100)), undefined);
  });
});

describe("downloadFormatter", () => {
  let server: Server;
  let base: string;
  let directory: string;
  let packed: Buffer;

  before(async () => {
    packed = await tarGz({ "ktrs-v0.5.3-x86_64-apple-darwin/ktrs": "#!/bin/sh\ncat\n" });
    server = createServer((request, response) => {
      const body = request.url === "/ktrs.tar.gz" ? packed : undefined;
      response.writeHead(body ? 200 : 404).end(body);
    });
    await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
    base = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
    directory = await fs.mkdtemp(path.join(os.tmpdir(), "kotlin-analyzer-formatter-"));
  });

  after(async () => {
    server.close();
    await fs.rm(directory, { recursive: true, force: true });
  });

  function asset(sha256Hex: string): FormatterAsset {
    return {
      ...formatterAsset("ktrs", "darwin", "x64")!,
      url: `${base}/ktrs.tar.gz`,
      sha256: sha256Hex,
    };
  }

  it("writes the program out of an archive with the pinned checksum, executable", async () => {
    const destination = path.join(directory, "good", "ktrs");
    await downloadFormatter(asset(sha256(packed)), destination);
    assert.equal(await fs.readFile(destination, "utf8"), "#!/bin/sh\ncat\n");
    await fs.access(destination, fs.constants.X_OK);
  });

  it("keeps nothing when the checksum isn't the pinned one", async () => {
    const destination = path.join(directory, "tampered", "ktrs");
    await assert.rejects(downloadFormatter(asset("0".repeat(64)), destination), ChecksumMismatch);
    await assert.rejects(fs.access(destination));
  });
});
