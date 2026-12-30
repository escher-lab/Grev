# Has somebody go through the trial of the installer (installed.mjs) who is no administrator. On
# GitHub's computers everything runs as one, and for an administrator the installer and WebView2 do
# some things in another way. The person is made here, and has a space in the name, as many have.
# (Windows PowerShell reads this file, so it holds plain ASCII only.)
#
#   powershell -File tools/trial/person.ps1 <folder>
param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') {
    throw 'This adds a person to the computer. It is for the computers of GitHub only.'
}
$utf8 = New-Object Text.UTF8Encoding $false
[Console]::OutputEncoding = $utf8

$name = 'Sam Quill'
$password = New-Object Security.SecureString
"$([Guid]::NewGuid()) aA1!".ToCharArray() | ForEach-Object { $password.AppendChar($_) }
$null = New-LocalUser -Name $name -Password $password -PasswordNeverExpires
# The group is that of all who use the computer, whatever Windows calls it in its own language.
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $name

# The project is to be read, and in the folder pictures are to be kept.
$project = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Folder = (Resolve-Path -LiteralPath $Folder).Path
foreach ($right in @($project, 'RX'), @($Folder, 'M')) {
    $said = & icacls $right[0] /grant "${name}:(OI)(CI)$($right[1])" /Q
    if ($LASTEXITCODE -ne 0) { throw "$said" }
}

$start = New-Object Diagnostics.ProcessStartInfo
$start.FileName = (Get-Command node.exe).Source
$start.Arguments = '"{0}" "{1}"' -f (Join-Path $PSScriptRoot 'installed.mjs'), $Folder
$start.WorkingDirectory = $Folder
$start.UserName = $name
$start.Domain = $env:COMPUTERNAME
$start.Password = $password
$start.LoadUserProfile = $true
$start.UseShellExecute = $false
$start.RedirectStandardInput = $true
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
$start.StandardOutputEncoding = $utf8
$start.StandardErrorEncoding = $utf8
$trial = [Diagnostics.Process]::Start($start)
$trial.StandardInput.Close()
$faults = $trial.StandardError.ReadToEndAsync()
while ($null -ne ($line = $trial.StandardOutput.ReadLine())) { [Console]::WriteLine($line) }
$trial.WaitForExit()
[Console]::WriteLine($faults.Result)
exit $trial.ExitCode
