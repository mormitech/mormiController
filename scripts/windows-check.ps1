# Installs the package like a user would, drives the installed program with a virtual
# controller (it moves the real pointer and types real text), and uninstalls it again.
# For CI: it takes over the desktop and leaves screenshots in .\shots.
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force shots | Out-Null
$app = "$env:LOCALAPPDATA\Programs\mormiController"
$exe = "$app\mormicontroller.exe"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$quiet = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'

Start-Process -Wait .\mormiController-windows-x64-setup.exe -ArgumentList $quiet
foreach ($f in 'mormicontroller.exe', 'LICENSE', 'licenses\SDL-zlib.txt', 'unins000.exe') {
  if (-not (Test-Path "$app\$f")) { throw "missing $f" }
}
if ((Get-ItemProperty $run).mormiController -ne "`"$exe`"") { throw 'does not start at login' }
"installed, starts at login"

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Save-Screen($name) {
  $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  try {
    [System.Drawing.Graphics]::FromImage($bmp).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $bmp.Save("$pwd\shots\$name.png")
  } catch { "no screenshot: $_" }
}
$test = Start-Process $exe selftest -PassThru -RedirectStandardOutput shots\selftest.txt -RedirectStandardError shots\selftest-err.txt
$null = $test.Handle # or the exit code gets lost
for ($i = 0; -not $test.HasExited -and $i -lt 60; $i++) {
  Start-Sleep -Milliseconds 700
  Save-Screen ('{0:d2}' -f $i)
}
Get-Content shots\selftest.txt, shots\selftest-err.txt
if (-not $test.HasExited) { $test.Kill(); throw 'the self-test hangs' }
if ($test.ExitCode -ne 0) { throw "the self-test failed ($($test.ExitCode))" }

# the resident program: stays up, runs only once, and costs next to nothing at rest
$first = Start-Process $exe -PassThru -RedirectStandardError shots\run-err.txt
Start-Sleep 4
Get-Content shots\run-err.txt
Save-Screen 'resident'
if ($first.HasExited) { throw 'the program does not stay up' }
$second = Start-Process $exe -PassThru
if (-not $second.WaitForExit(5000)) { throw 'a second copy runs too' }
$first.Refresh(); $cpu = $first.TotalProcessorTime.TotalMilliseconds
Start-Sleep 5
$first.Refresh(); $used = $first.TotalProcessorTime.TotalMilliseconds - $cpu
"at rest: $([math]::Round($used / 50, 2))% of one core, $([math]::Round($first.PrivateMemorySize64 / 1MB)) MB"

Start-Process $exe 'probe', '--once' -Wait -RedirectStandardOutput shots\probe.txt
Get-Content shots\probe.txt

# with the program still running: the uninstaller has to stop it
Start-Process -Wait "$app\unins000.exe" -ArgumentList $quiet
Start-Sleep 3
if (Test-Path $exe) { throw 'uninstall left the program' }
if ((Get-ItemProperty $run).PSObject.Properties.Name -contains 'mormiController') { throw 'uninstall left the login entry' }
"uninstalled cleanly"
