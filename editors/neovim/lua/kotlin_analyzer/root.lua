-- Which directory the server opens for a buffer: the build's root.

local root = {}

local SETTINGS = { "settings.gradle.kts", "settings.gradle" }
local BUILD = { "build.gradle.kts", "build.gradle" }
local POM = "pom.xml"

--- The Maven build holding the buffer: from the nearest directory with a
--- `pom.xml`, up while the parent has one too (an aggregator's modules sit
--- below it); nil when no directory above has one.
---@param buffer integer
---@return string?
local function maven_build(buffer)
  local build = vim.fs.root(buffer, { POM })
  if not build then
    return nil
  end
  local parent = vim.fs.dirname(build)
  while parent ~= build and vim.uv.fs_stat(vim.fs.joinpath(parent, POM)) do
    build = parent
    parent = vim.fs.dirname(build)
  end
  return build
end

--- The nearest directory with a Gradle settings file (the build's root,
--- not a module's); else the Maven build's root; else the version-control
--- root; else the nearest directory with a Gradle build file; else the
--- buffer's own directory.
---@param buffer integer
---@return string
function root.of(buffer)
  return vim.fs.root(buffer, SETTINGS)
    or maven_build(buffer)
    or vim.fs.root(buffer, { ".git" })
    or vim.fs.root(buffer, BUILD)
    or vim.fs.dirname(vim.api.nvim_buf_get_name(buffer))
end

return root
