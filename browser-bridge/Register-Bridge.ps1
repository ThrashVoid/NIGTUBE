param([string]$AppPath=(Join-Path (Split-Path $PSScriptRoot -Parent) 'SkewPlay.exe'))
$ErrorActionPreference='Stop'
$AppPath=(Resolve-Path -LiteralPath $AppPath).Path
$extension=Get-Content -LiteralPath (Join-Path $PSScriptRoot 'manifest.json') -Raw | ConvertFrom-Json
$hash=[Security.Cryptography.SHA256]::HashData([Convert]::FromBase64String($extension.key))
$id=-join ($hash[0..15] | ForEach-Object { [char](97+($_ -shr 4));[char](97+($_ -band 15)) })
$hostManifest=@{name='com.nigtube.bridge';description='SkewPlay browser connection';path=$AppPath;type='stdio';allowed_origins=@("chrome-extension://$id/")}
$hostPath=Join-Path $PSScriptRoot 'com.nigtube.bridge.json'
$hostManifest | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $hostPath -Encoding utf8
foreach($browser in @('Google\Chrome','BraveSoftware\Brave-Browser','Microsoft\Edge')){
 $registryPath="HKCU:\Software\$browser\NativeMessagingHosts\com.nigtube.bridge"
 New-Item -Path $registryPath -Force | Out-Null
 Set-Item -LiteralPath $registryPath -Value $hostPath
}
Write-Output "SkewPlay bridge registered for this Windows user. Extension ID: $id"
