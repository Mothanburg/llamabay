param([switch]$Build)
$ErrorActionPreference = "Stop"
$arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant()
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products '*' -property installationPath
if (!$vs) { throw "Visual Studio C++ Build Tools missing" }
$compiler = Get-ChildItem "$vs\VC\Tools\MSVC\*\bin\Host$arch\$arch\cl.exe" |
    Sort-Object FullName -Descending | Select-Object -First 1
if (!$compiler) { throw "MSVC compiler missing for $arch" }
Write-Host "MSVC $compiler"

function Find-SdkTool($name) {
    $kits = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
    foreach ($cpu in (@($arch, 'x64', 'x86') | Select-Object -Unique)) {
        $tool = Get-ChildItem "$kits\*\$cpu\$name.exe" |
            Sort-Object FullName -Descending | Select-Object -First 1
        if ($tool) { return $tool.FullName }
    }
    throw "Windows SDK tool missing: $name.exe"
}

$rc = Find-SdkTool 'rc'
$env:GPUI_FXC_PATH = Find-SdkTool 'fxc'
Write-Host "Windows SDK $rc $env:GPUI_FXC_PATH"
# fxc returns a nonzero status for /?. Exercise the same compiler profile as D3D11.
$probe = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
try {
    'float4 main() : SV_Target { return float4(0, 0, 0, 1); }' |
        Set-Content -Encoding ascii "$probe.hlsl"
    & $env:GPUI_FXC_PATH /nologo /T ps_5_0 /E main /Fo "$probe.cso" "$probe.hlsl"
    if ($LASTEXITCODE -or !(Get-Item "$probe.cso").Length) { throw "Shader compilation failed" }
} finally {
    Remove-Item "$probe.hlsl", "$probe.cso" -ErrorAction SilentlyContinue
}
if ($arch -eq 'arm64') {
    $clang = Get-Command clang-cl.exe -ErrorAction SilentlyContinue
    if (!$clang) {
        $clang = Get-ChildItem "$vs\VC\Tools\Llvm\*\bin\clang-cl.exe" |
            Sort-Object FullName | Select-Object -First 1
        if (!$clang) { throw "Install LLVM clang-cl for Windows ARM64" }
        $env:PATH = "$($clang.DirectoryName);$env:PATH"
        if ($env:GITHUB_PATH) { $clang.DirectoryName >> $env:GITHUB_PATH }
    }
    clang-cl --version
    if ($LASTEXITCODE) { throw "Cannot run clang-cl" }
}
if ($env:GITHUB_ENV) { "GPUI_FXC_PATH=$env:GPUI_FXC_PATH" >> $env:GITHUB_ENV }
if ($Build) {
    $res = Join-Path $PWD 'target\llamabay.res'
    New-Item -ItemType Directory -Force target | Out-Null
    Push-Location packaging
    try {
        & $rc /fo $res llamabay.rc
        if ($LASTEXITCODE) { throw "Failed to compile the application icon" }
    } finally { Pop-Location }
    cargo rustc --release --locked -p llamabay --bin llamabay -- -C "link-arg=$res"
    if ($LASTEXITCODE) { throw "Windows release build failed" }
}
