$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
$priorTarget = $env:CARGO_TARGET_DIR
$priorFlags = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $platform = "x86_64-pc-windows-gnu"
    $env:CARGO_TARGET_DIR = Join-Path $PSScriptRoot 'target\portable-build'
    $output = "$env:CARGO_TARGET_DIR\$platform\release"
    $flags = if ($priorFlags) { $priorFlags } elseif ($env:RUSTFLAGS) { ($env:RUSTFLAGS -split ' +') -join [char]31 }
    $env:CARGO_ENCODED_RUSTFLAGS = (@($flags, "--remap-path-prefix=$env:USERPROFILE=/build", "-Cstrip=symbols") | Where-Object { $_ }) -join [char]31
    cargo fmt --check
    if ($LASTEXITCODE) { throw 'Format check failed' }
    cargo clippy --locked --release --target $platform -- -D warnings
    if ($LASTEXITCODE) { throw 'Clippy failed' }
    $events = cargo build --locked --release --target $platform --message-format=json-render-diagnostics
    if ($LASTEXITCODE) { throw 'Build failed' }
    $loader = $events | ForEach-Object { $_ | ConvertFrom-Json } |
        Where-Object { $_.reason -eq 'build-script-executed' -and $_.package_id -match 'webview2-com-sys' } |
        ForEach-Object { Join-Path $_.out_dir 'x64\WebView2Loader.dll' }
    if (!$loader) { throw 'Could not locate WebView2Loader.dll' }
    Copy-Item -LiteralPath $loader -Destination $output -Force
    $exe = Join-Path $output 'facebook-viewer.exe'
    $framework = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319'
    $assembly = Join-Path $output 'ViewerTimeline.dll'
    $refs = 'WindowsBase','PresentationCore','PresentationFramework','UIAutomationTypes','UIAutomationProvider' |
        ForEach-Object { "/reference:$framework\WPF\$_.dll" }
    & "$framework\csc.exe" /nologo /target:library /optimize+ /warnaserror+ /codepage:65001 /reference:System.Xaml.dll "/out:$assembly" @refs src\Timeline.cs
    if ($LASTEXITCODE) { throw 'WPF timeline build failed' }
    $sounds = Join-Path $output 'sounds'
    New-Item -ItemType Directory -Path $sounds -Force | Out-Null
    $files = [ordered]@{
        'facebook-viewer.exe' = $exe
        'WebView2Loader.dll' = "$output\WebView2Loader.dll"
        'ViewerTimeline.dll' = $assembly
        '01 시작 안내.txt' = 'docs\start.txt'
        '02 키보드 도움말.txt' = 'src\help.txt'
        '03 문제 해결과 의견 보내기.txt' = 'docs\feedback.txt'
        '04 릴리스 노트.txt' = 'docs\release-notes.txt'
    }
    foreach ($lang in 'en','zh-Hans','ja') {
        $files["docs/$lang/01 Start.txt"] = "locales\start.$lang.txt"
        $files["docs/$lang/02 Keyboard help.txt"] = "locales\help.$lang.txt"
    }
    foreach ($name in 'loading.wav','loaded.wav','scrap-a.wav','scrap-s.wav','favorite.wav','back.wav','interaction.wav','post.wav','notification.wav','message-out.wav','message-in.wav','login-open.wav','login-success.wav','logout.wav','exit.wav') {
        Copy-Item -LiteralPath (Join-Path 'sounds' $name) -Destination $sounds -Force
        $files["sounds/$name"] = Join-Path $sounds $name
    }
    $metadata = cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cannot determine release version' }
    $version = $metadata.packages[0].version
    $setup = "FacebookViewer-$version-Setup-x64.exe"
    $payload = Join-Path $PSScriptRoot 'target\setup-files'
    $install = @()
    $uninstall = @()
    $dirs = @()
    $package = [ordered]@{}
    foreach ($entry in $files.GetEnumerator()) {
        $relative = $entry.Key.Replace('/', '\')
        $path = Join-Path $payload $relative
        $parent = Split-Path $path
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
        if ($relative.EndsWith('.txt')) {
            $body = [IO.File]::ReadAllText((Resolve-Path -LiteralPath $entry.Value).Path) -replace '\r?\n', [Environment]::NewLine
            [IO.File]::WriteAllText($path, "Facebook Viewer $version`r`n`r`n$body", [Text.UTF8Encoding]::new($true))
            $package[$entry.Key] = $path
        } else {
            Copy-Item -LiteralPath $entry.Value -Destination $path -Force
        }
        $sub = Split-Path $relative -Parent
        if ($sub) { $dirs += $sub }
        $install += 'SetOutPath "$INSTDIR\' + $sub + '"'
        if ($sub -eq 'sounds') { $install += 'SetOverwrite off' }
        $install += 'File "target\setup-files\' + $relative + '"'
        if ($sub -eq 'sounds') { $install += 'SetOverwrite on' }
        $uninstall += 'Delete "$INSTDIR\' + $relative + '"'
    }
    $uninstall += 'IfErrors failed'
    foreach ($sub in (($dirs + 'docs') | Sort-Object -Unique -Descending)) {
        $uninstall += 'RMDir "$INSTDIR\' + $sub + '"'
    }
    $uninstall += 'ClearErrors'
    Set-Content target\install-files.nsh -Encoding UTF8 -Value $install
    Set-Content target\uninstall-files.nsh -Encoding UTF8 -Value $uninstall
    & makensis /V2 /INPUTCHARSET UTF8 "/DVERSION=$version" installer.nsi
    if ($LASTEXITCODE) { throw 'NSIS installer build failed' }
    $package[$setup] = Join-Path $PSScriptRoot "target\$setup"
    Write-Output "Built $setup"
    Write-Output "SHA256 $((Get-FileHash -LiteralPath $package[$setup]).Hash)"
    $folder = "FacebookViewer-$version-win-x64"
    $dest = Join-Path $PSScriptRoot "target\$folder.zip"
    $temp = "$dest.$([guid]::NewGuid()).tmp"
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    try {
        # Only package the named files, never a running app's data directory.
        $zip = [IO.Compression.ZipFile]::Open($temp, 'Create', [Text.Encoding]::UTF8)
        try {
            foreach ($entry in $package.GetEnumerator()) {
                [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $entry.Value, "$folder/$($entry.Key)")
            }
        } finally { $zip.Dispose() }
        Copy-Item -LiteralPath $temp -Destination $dest -Force
    } finally {
        if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp }
    }
    Copy-Item -LiteralPath $dest -Destination 'target\FacebookViewer.zip' -Force
    Write-Output "Built $dest"
    Write-Output "SHA256 $((Get-FileHash -LiteralPath $dest).Hash)"
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $priorFlags
    $env:CARGO_TARGET_DIR = $priorTarget
    Pop-Location
}
