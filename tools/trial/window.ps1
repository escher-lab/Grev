# Works the windows that are not made of Grev's own pages, for the trials: the installer's, the
# uninstaller's, and the one that says why Grev cannot start. It reads what they say, presses their
# buttons and takes their picture. (Windows PowerShell reads this file, so it holds plain ASCII only.)
#
#   powershell -File window.ps1 -Do read -Title "Grev Setup"
#   powershell -File window.ps1 -Do press -Title "Grev Setup" -Name "Next >"
#   powershell -File window.ps1 -Do tick -Title "Grev Uninstall" -Name "Clear Grev's settings"
#   powershell -File window.ps1 -Do picture -Title "Grev Setup" -File welcome.png
#   powershell -File window.ps1 -Do draw -File receipt.jpg -Name "one line|the next"
#   powershell -File window.ps1 -Do windows
#
# It waits for the window, and for what is to be pressed in it, for as many seconds as it is told.
param(
    [Parameter(Mandatory)]
    [ValidateSet('read', 'press', 'tick', 'picture', 'minimise', 'state', 'draw', 'screen', 'windows')]
    [string]$Do,
    [string]$Title,
    [string]$Name,
    [string]$File,
    [int]$Seconds = 30
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, UIAutomationClientsideProviders
Add-Type -Namespace Trial -Name Native -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr context);
[DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr window, int how);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern IntPtr GetParent(IntPtr window);
[DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr window);
[DllImport("user32.dll")] public static extern bool RedrawWindow(IntPtr window, IntPtr area, IntPtr region, uint how);
[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr canvas, uint how);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Place place);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint what, IntPtr one, IntPtr other);
public struct Place { public int Left, Top, Right, Bottom; }
'@
# Otherwise a picture is of the size that the window would have on an ordinary screen.
$null = [Trial.Native]::SetProcessDpiAwarenessContext([IntPtr](-4))

# A receipt, as a photograph of one would show it.
if ($Do -eq 'draw') {
    $picture = New-Object Drawing.Bitmap 1000, 1300
    $canvas = [Drawing.Graphics]::FromImage($picture)
    $canvas.Clear([Drawing.Color]::White)
    $canvas.TextRenderingHint = 'AntiAlias'
    $letters = New-Object Drawing.Font 'Arial', 40
    $top = 110
    foreach ($line in $Name.Split('|')) {
        $canvas.DrawString($line, $letters, [Drawing.Brushes]::Black, 110, $top)
        $top += 105
    }
    $picture.Save($File, [Drawing.Imaging.ImageFormat]::Jpeg)
    exit
}

if ($Do -eq 'screen') {
    $all = [Windows.Forms.SystemInformation]::VirtualScreen
    $picture = New-Object Drawing.Bitmap $all.Width, $all.Height
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen($all.Location, [Drawing.Point]::Empty, $all.Size)
    $picture.Save($File, [Drawing.Imaging.ImageFormat]::Png)
    exit
}

$end = (Get-Date).AddSeconds($Seconds)
function Wait-For([string]$What, [scriptblock]$Ask) {
    while ($true) {
        $found = & $Ask
        if ($found) { return $found }
        if ((Get-Date) -gt $end) { throw "$What was not there after $Seconds seconds." }
        Start-Sleep -Milliseconds 200
    }
}

# In PowerShell, what tells a button of Windows from a box has to be named by hand. The first time
# always fails.
$known = [UIAutomationClientsideProviders.UIAutomationClientSideProviders].Assembly.GetName()
foreach ($time in 1, 2) {
    try { [Windows.Automation.ClientSettings]::RegisterClientSideProviderAssembly($known) }
    catch { if ($time -eq 2) { throw } }
}

$properties = [Windows.Automation.AutomationElement]
$everything = [Windows.Automation.Condition]::TrueCondition

# Which windows there are, and what the small ones say. This is for a trial that has stopped.
if ($Do -eq 'windows') {
    foreach ($each in $properties::RootElement.FindAll('Children', $everything)) {
        $of = (Get-Process -Id $each.Current.ProcessId -ErrorAction SilentlyContinue).Name
        "${of}: '$($each.Current.Name)' ($($each.Current.ClassName))"
        if ($each.Current.ClassName -eq '#32770') {
            foreach ($part in $each.FindAll('Descendants', $everything)) {
                if ($part.Current.Name) { "    $($part.Current.Name)" }
            }
        }
    }
    exit
}

# An installer puts a space behind its title on some of its pages.
$window = Wait-For "The window '$Title'" {
    $properties::RootElement.FindAll('Children', $everything) |
        Where-Object { $_.Current.Name.Trim() -eq $Title } |
        Select-Object -First 1
}
$handle = [IntPtr]$window.Current.NativeWindowHandle

function Get-Kind($Part) { $Part.Current.ControlType.ProgrammaticName -replace '^ControlType\.', '' }

# What is in the window of one kind, such as a button, and has a name that begins like this.
function Find-Part([string]$Kind) {
    $part = Wait-For "'$Name' in '$Title'" {
        $window.FindAll('Descendants', $everything) |
            Where-Object { $_.Current.Name.StartsWith($Name) -and $_.Current.IsEnabled } |
            Where-Object { (Get-Kind $_) -eq $Kind -and $_.Current.NativeWindowHandle -ne 0 } |
            Select-Object -First 1
    }
    [IntPtr]$part.Current.NativeWindowHandle
}

# One of Windows' own messages reaches a window whether or not that is in front.
function Send-Message([IntPtr]$To, [uint32]$What, [int]$One, [IntPtr]$Other) {
    if (-not [Trial.Native]::PostMessageW($To, $What, [IntPtr]$One, $Other)) {
        throw "'$Title' could not be told of '$Name'."
    }
}

switch ($Do) {
    'read' {
        foreach ($part in $window.FindAll('Descendants', $everything)) {
            $kind = Get-Kind $part
            $said = $part.Current.Name
            $pattern = $null
            if ($kind -eq 'Edit' -and $part.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$pattern)) {
                $said = $pattern.Current.Value
            }
            if ($kind -eq 'CheckBox' -and $part.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref]$pattern)) {
                $kind = "CheckBox $($pattern.Current.ToggleState)"
            }
            if (-not $part.Current.IsEnabled) { $kind = "$kind, greyed" }
            if ($said) { "${kind}: $said" }
        }
    }
    'press' {
        # This is what a button tells the window around it when somebody clicks it (WM_COMMAND). To
        # have the button itself clicked (BM_CLICK) does nothing on an installer's last page, unless
        # that is in front.
        $button = Find-Part 'Button'
        Send-Message ([Trial.Native]::GetParent($button)) 0x111 ([Trial.Native]::GetDlgCtrlID($button)) $button
    }
    'tick' {
        Send-Message (Find-Part 'CheckBox') 0xF1 1 ([IntPtr]::Zero) # BM_SETCHECK, to BST_CHECKED
    }
    'picture' {
        $place = New-Object Trial.Native+Place
        $null = [Trial.Native]::GetWindowRect($handle, [ref]$place)
        $picture = New-Object Drawing.Bitmap ($place.Right - $place.Left), ($place.Bottom - $place.Top)
        $canvas = [Drawing.Graphics]::FromImage($picture)
        $drawn = $canvas.GetHdc()
        # What has only just come up may not be drawn yet. So the window draws all of itself afresh, and
        # then the picture is of what the screen shows.
        $null = [Trial.Native]::RedrawWindow($handle, [IntPtr]::Zero, [IntPtr]::Zero, 0x585)
        Start-Sleep -Milliseconds 300
        $null = [Trial.Native]::PrintWindow($handle, $drawn, 2)
        $canvas.ReleaseHdc($drawn)
        $picture.Save($File, [Drawing.Imaging.ImageFormat]::Png)
    }
    'minimise' {
        $null = [Trial.Native]::ShowWindowAsync($handle, 6)
        $null = Wait-For "'$Title', minimised" { [Trial.Native]::IsIconic($handle) }
    }
    'state' {
        if ([Trial.Native]::IsIconic($handle)) { 'minimised' }
        elseif ([Trial.Native]::GetForegroundWindow() -eq $handle) { 'in front' }
        else { 'behind' }
    }
}
