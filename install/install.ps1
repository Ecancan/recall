# Recall installer for Windows (x64 / arm64). No Python, no admin rights needed.
#   irm https://github.com/Ecancan/recall/releases/latest/download/install.ps1 | iex
#   # central MCP server for every harness:
#   & ([scriptblock]::Create((irm .../install.ps1))) -Remote https://host:8443/mcp -TokenFile $HOME\.config\recall\mcp.token
#   # upgrade later with: recall upgrade
param(
  [string]$Remote = "",
  [string]$TokenFile = "",
  [switch]$Local,
  [string]$Version = $(if ($env:RECALL_VERSION) { $env:RECALL_VERSION } else { "latest" }),
  [string]$Dir = $(if ($env:RECALL_INSTALL_DIR) { $env:RECALL_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "Programs\recall" }),
  [string]$Repo = $(if ($env:RECALL_REPO) { $env:RECALL_REPO } else { "Ecancan/recall" })
)
$ErrorActionPreference = "Stop"
$arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "aarch64" } else { "x86_64" }
$target = "$arch-pc-windows-msvc"
$asset = "recall-$target.zip"
$base = if ($Version -eq "latest") { "https://github.com/$Repo/releases/latest/download" } else { "https://github.com/$Repo/releases/download/$Version" }
$tmp = Join-Path ([IO.Path]::GetTempPath()) ("recall-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
  Write-Host "recall-install: downloading $asset ($Version)"
  Invoke-WebRequest "$base/$asset" -OutFile "$tmp\$asset" -UseBasicParsing
  Invoke-WebRequest "$base/SHA256SUMS" -OutFile "$tmp\SHA256SUMS" -UseBasicParsing
  $line = Get-Content "$tmp\SHA256SUMS" | Where-Object { $_ -match " $([regex]::Escape($asset))$" }
  if (-not $line) { throw "$asset not listed in SHA256SUMS" }
  $want = ($line -split "\s+")[0].ToLower()
  $got = (Get-FileHash "$tmp\$asset" -Algorithm SHA256).Hash.ToLower()
  if ($want -ne $got) { throw "checksum mismatch for $asset" }
  Expand-Archive "$tmp\$asset" -DestinationPath $tmp -Force
  New-Item -ItemType Directory -Force -Path $Dir | Out-Null
  $dest = Join-Path $Dir "recall.exe"
  # A running recall.exe (e.g. an MCP server, or `recall upgrade` itself) cannot be overwritten,
  # but it can be renamed; the old file is removed on the next install.
  Remove-Item "$dest.old" -Force -ErrorAction SilentlyContinue
  if (Test-Path $dest) { Move-Item $dest "$dest.old" -Force }
  Copy-Item "$tmp\recall-$target\recall.exe" $dest -Force
} finally { Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue }
$bin = Join-Path $Dir "recall.exe"
Write-Host "recall-install: installed $(& $bin --version) -> $bin"
$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if (($userPath -split ";") -notcontains $Dir) {
  [Environment]::SetEnvironmentVariable("Path", "$userPath;$Dir", "User")
  Write-Host "recall-install: added $Dir to your user PATH (open a new terminal)"
}
& $bin migrate --apply
if ($LASTEXITCODE -ne 0) { Write-Host "recall-install: migrate reported problems (see above); backups are in ~\.recall\backups" }
if ($Remote) {
  $a = @("install", "all", "--remote", $Remote)
  if ($TokenFile) { $a += @("--token-file", $TokenFile) }
  & $bin @a
} elseif ($Local) { & $bin install all --no-service }
else { Write-Host "recall-install: next: recall install all  |  recall install all --remote <url> --token-file <file>" }
