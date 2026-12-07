param([string]$LlvmBin = 'C:\Program Files\LLVM\bin')

$ErrorActionPreference = 'Stop'
foreach ($tool in 'clang.exe', 'ld.lld.exe') {
    if (!(Test-Path -LiteralPath (Join-Path $LlvmBin $tool) -PathType Leaf)) {
        throw "Missing $tool in $LlvmBin"
    }
}
$llvm = (Resolve-Path -LiteralPath $LlvmBin).Path
Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
try {
    New-Item -ItemType Directory -Force target/plugin-sdk | Out-Null
    & "$llvm\clang.exe" --target=aarch64-linux-gnu -fuse-ld=lld -std=c11 -O2 `
      -ffreestanding -fno-builtin -fno-stack-protector -fvisibility=hidden `
      -fPIC -nostdlib -shared '-Wl,--no-undefined,-soname,hello_world.so,-z,max-page-size=65536,--hash-style=both' `
      -Ireferences/natartos-source/include plugin-sdk/hello_world.c -o target/plugin-sdk/hello_world.so
    if ($LASTEXITCODE -ne 0) { throw 'Clang or LLD failed' }
    Copy-Item -LiteralPath plugin-sdk/hello_world.json -Destination target/plugin-sdk/hello_world.json
} finally {
    Pop-Location
}
