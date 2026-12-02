-- The server's GitHub releases: which asset fits this machine, and
-- installing it with its checksum verified (curl, gzip and shasum/sha256sum;
-- on Windows curl, PowerShell and certutil, which it comes with).

local release = {}

local is_windows = vim.fn.has("win32") == 1

--- A program's file name here: `name.exe` on Windows.
---@param name string
---@param windows boolean|nil whether for Windows (default: this machine)
---@return string
function release.executable(name, windows)
  if windows == nil then
    windows = is_windows
  end
  return windows and name .. ".exe" or name
end

release.DOWNLOADS = "https://github.com/bash-spbu/kotlin-analyzer/releases/download"

--- This machine's Rust target triple, or nil and why there's no release.
---@param uname { sysname: string, machine: string }|nil as libuv names the system (default: this one)
---@return string|nil triple
---@return string|nil reason
function release.target(uname)
  uname = uname or vim.uv.os_uname()
  local systems = { Darwin = "apple-darwin", Linux = "unknown-linux-gnu", Windows_NT = "pc-windows-msvc" }
  local machines = { arm64 = "aarch64", aarch64 = "aarch64", x86_64 = "x86_64", amd64 = "x86_64", AMD64 = "x86_64" }
  local system = systems[uname.sysname]
  local machine = machines[uname.machine]
  if system == "pc-windows-msvc" and machine ~= nil then
    -- Windows on ARM runs the x64 build, emulated: there's no ARM one.
    machine = "x86_64"
  end
  if system == nil then
    return nil, "no kotlin-analyzer release for " .. uname.sysname
  end
  if machine == nil then
    return nil, "no kotlin-analyzer release for " .. uname.machine
  end
  return machine .. "-" .. system, nil
end

---@param triple string
---@return string
function release.asset(triple)
  return "kotlin-analyzer-" .. triple .. ".gz"
end

--- Where release `version` is downloaded from (KOTLIN_ANALYZER_DOWNLOADS
--- overrides the base, for tests).
---@param version string
---@return string
function release.url(version)
  local base = vim.env.KOTLIN_ANALYZER_DOWNLOADS or release.DOWNLOADS
  return base .. "/v" .. version
end

--- Where a downloaded release lives: one directory per version.
---@param version string
---@return string
function release.binary(version)
  return vim.fs.joinpath(vim.fn.stdpath("data"), "kotlin-analyzer", version, release.executable("kotlin-analyzer"))
end

--- Runs `command` (with `environment` added to this one's), resuming the
--- calling coroutine with its result.
local function run(command, environment)
  local thread = coroutine.running()
  vim.system(command, { text = true, env = environment }, function(result)
    vim.schedule(function()
      coroutine.resume(thread, result)
    end)
  end)
  return coroutine.yield()
end

local function sha256(file)
  if is_windows then
    -- "SHA256 hash of <file>:", the hash (spaced between bytes on older
    -- Windows), "CertUtil: … completed successfully."
    local result = run({ "certutil", "-hashfile", file, "SHA256" })
    if result.code ~= 0 then
      return nil
    end
    for _, line in ipairs(vim.split(result.stdout, "\r?\n")) do
      local hash = line:gsub("%s", "")
      if #hash == 64 and hash:match("^%x+$") then
        return hash
      end
    end
    return nil
  end
  local tool = vim.fn.executable("sha256sum") == 1 and { "sha256sum", file } or { "shasum", "-a", "256", file }
  local result = run(tool)
  if result.code ~= 0 then
    return nil
  end
  return vim.split(result.stdout, "%s")[1]
end

--- Unpacks `packed` (a `.gz`) next to it, without its `.gz`; on Windows,
--- which has no gzip, with .NET's GZipStream (paths passed in the
--- environment, never in the script).
local function gunzip(packed)
  local result
  if is_windows then
    local script = "$i=[IO.File]::OpenRead($env:KOTLIN_ANALYZER_PACKED);"
      .. "$o=[IO.File]::Create($env:KOTLIN_ANALYZER_UNPACKED);"
      .. "$g=New-Object IO.Compression.GZipStream($i,[IO.Compression.CompressionMode]::Decompress);"
      .. "$g.CopyTo($o);$o.Close();$g.Close()"
    result = run({ "powershell", "-NoProfile", "-NonInteractive", "-Command", script }, {
      KOTLIN_ANALYZER_PACKED = packed,
      KOTLIN_ANALYZER_UNPACKED = (packed:gsub("%.gz$", "")),
    })
  else
    result = run({ "gzip", "-d", "-f", packed })
  end
  return result
end

local function download(url, file)
  local result = run({ "curl", "--fail", "--silent", "--show-error", "--location", "--output", file, url })
  if result.code ~= 0 then
    error(("downloading %s: %s"):format(url, vim.trim(result.stderr)), 0)
  end
end

--- Installs release `version` at `release.binary(version)`. Runs in a
--- coroutine; `on_done(error)` gets nil on success. A failed install never
--- leaves a binary behind.
---@param version string
---@param on_done fun(error: string|nil)
function release.install(version, on_done)
  coroutine.wrap(function()
    local ok, failure = pcall(function()
      local triple, reason = release.target()
      if triple == nil then
        error(reason, 0)
      end
      local asset = release.asset(triple)
      local work = vim.fn.tempname()
      vim.fn.mkdir(work, "p")
      local packed = vim.fs.joinpath(work, asset)
      download(release.url(version) .. "/" .. asset, packed)
      download(release.url(version) .. "/" .. asset .. ".sha256", packed .. ".sha256")
      local expected = vim.split(vim.trim(table.concat(vim.fn.readfile(packed .. ".sha256"), "\n")), "%s")[1]
      local actual = sha256(packed)
      if actual == nil or actual:lower() ~= expected:lower() then
        vim.fn.delete(work, "rf")
        error(("%s has SHA-256 %s, the release says %s"):format(asset, tostring(actual), expected), 0)
      end
      local unpacked = gunzip(packed)
      if unpacked.code ~= 0 then
        error("unpacking " .. asset .. ": " .. vim.trim(unpacked.stderr), 0)
      end
      local destination = release.binary(version)
      vim.fn.mkdir(vim.fs.dirname(destination), "p")
      local binary = packed:gsub("%.gz$", "")
      if not is_windows then
        assert(vim.uv.fs_chmod(binary, tonumber("755", 8)))
      end
      assert(vim.uv.fs_rename(binary, destination))
      vim.fn.delete(work, "rf")
    end)
    on_done(not ok and tostring(failure) or nil)
  end)()
end

return release
