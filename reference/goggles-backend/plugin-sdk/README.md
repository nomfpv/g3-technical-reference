# Hello World

Run in PowerShell from the backend root.

```powershell
.\plugin-sdk\Build-Hello.ps1
$llvm = 'C:\Program Files\LLVM\bin'
cargo build --offline --release --bin gogglesctl-backend
if ($LASTEXITCODE -ne 0) { throw 'Backend build failed' }
$be = (Resolve-Path target/release/gogglesctl-backend.exe).Path
$so = (Resolve-Path target/plugin-sdk/hello_world.so).Path
$sha = (Get-FileHash -LiteralPath $so -Algorithm SHA256).Hash.ToLowerInvariant()
& "$llvm\llvm-readobj.exe" --file-header --program-headers --dynamic-table --dyn-symbols $so
$validation = @{cmd='plugin.validate';path=$so;sha256=$sha} | ConvertTo-Json -Compress | & $be | ConvertFrom-Json
if (!$validation.ok -or !$validation.data.valid -or $validation.data.id -cne 'hello_world' -or
    !$validation.data.has_descriptor -or $validation.data.exports -cnotcontains 'natartos_mod_init') {
    throw 'Unexpected validation response'
}
$install = @{cmd='plugin.install';path=$so;sha256=$sha;safe_mode_first=$true;confirm=$validation.data.id}
$plan = $install | ConvertTo-Json -Compress | & $be --plan | Out-String
if (!(($plan | ConvertFrom-Json).ok)) { throw 'Install plan failed' }
$plan

```

Keep the ELF, sidecar, SHA-256, ELF inspection, validation response and install plan together.

```powershell
$out = "target/lane-d-capture/$([DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ'))"
New-Item -ItemType Directory $out -ErrorAction Stop | Out-Null
Copy-Item $so,target/plugin-sdk/hello_world.json $out
$sha | Set-Content "$out/hello.sha256"
& "$llvm\llvm-readobj.exe" --file-header --program-headers --dynamic-table --dyn-symbols $so | Set-Content "$out/elf.txt"
$validation | ConvertTo-Json -Depth 10 | Set-Content "$out/validation.json"
$plan | Set-Content "$out/plan.jsonl"
```
