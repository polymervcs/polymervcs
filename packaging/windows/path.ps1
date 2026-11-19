# Adds a folder to the machine-wide PATH, or removes it with -Remove.
param(
    [Parameter(Mandatory)][string]$Folder,
    [switch]$Remove
)
$ErrorActionPreference = 'Stop'
$key = 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
# Read unexpanded, so entries like %SystemRoot%\system32 are written back as they were.
$path = (Get-Item $key).GetValue('Path', '', 'DoNotExpandEnvironmentNames')
$entries = @($path -split ';' | Where-Object { $_ -and $_.TrimEnd('\') -ne $Folder.TrimEnd('\') })
if (-not $Remove) {
    $entries += $Folder
}
Set-ItemProperty -Path $key -Name Path -Type ExpandString -Value ($entries -join ';')
