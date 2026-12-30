# Installs the package like a user would, drives the installed program with a virtual
# controller (it moves the real pointer and types real text), and uninstalls it again.
# For CI: it takes over the desktop and leaves screenshots in .\shots.
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force shots | Out-Null
$app = "$env:ProgramFiles\mormiController"
$exe = "$app\mormicontroller.exe"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$quiet = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'

# over 0.1, which was installed for one user: it has to go
$old = "$env:LOCALAPPDATA\Programs\mormiController"
Invoke-WebRequest https://github.com/mormitech/mormiController/releases/download/v0.1.0/mormiController-windows-x64-setup.exe -OutFile old-setup.exe
Start-Process -Wait .\old-setup.exe -ArgumentList $quiet
if (-not (Test-Path "$old\mormicontroller.exe")) { throw '0.1 did not install' }
Start-Process -Wait .\mormiController-windows-x64-setup.exe -ArgumentList $quiet
for ($i = 0; (Test-Path "$old\mormicontroller.exe") -and $i -lt 10; $i++) { Start-Sleep 1 }
if (Test-Path "$old\mormicontroller.exe") { throw '0.1 is still there' }
if ((Get-ItemProperty $run).PSObject.Properties.Name -contains 'mormiController') { throw '0.1 still starts at login' }
foreach ($f in 'mormicontroller.exe', 'LICENSE', 'licenses\SDL-zlib.txt', 'unins000.exe') {
  if (-not (Test-Path "$app\$f")) { throw "missing $f" }
}
$task = Get-ScheduledTask mormiController
if ($task.Principal.RunLevel -ne 'Highest' -or -not $task.Triggers -or $task.Actions[0].Execute -ne $exe) { throw 'the task is wrong' }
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
# With Task Manager (an administrator's window) in front, an ordinary program cannot move the
# pointer. First without administrator rights, to be sure that this is the reason, then with.
Start-Process taskmgr
Start-Sleep 3
Save-Screen 'taskmgr'
Set-Content "$env:TEMP\ordinary.cmd" "@`"$exe`" selftest > `"$env:TEMP\ordinary.txt`" 2>&1" -Encoding ascii
runas /trustlevel:0x20000 "$env:TEMP\ordinary.cmd"
Start-Sleep 14
"--- without administrator rights, Task Manager open (failures expected):"
Get-Content "$env:TEMP\ordinary.txt" -ErrorAction SilentlyContinue | Tee-Object shots\ordinary.txt
Get-Process mormicontroller -ErrorAction SilentlyContinue | Stop-Process -Force
"--- with administrator rights, Task Manager open:"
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
Stop-Process -Name taskmgr -Force
Start-ScheduledTask mormiController # as at login
Start-Sleep 4
$first = Get-Process mormicontroller -ErrorAction SilentlyContinue
if (-not $first) { throw 'the task does not start the program' }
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
if (Get-ScheduledTask mormiController -ErrorAction SilentlyContinue) { throw 'uninstall left the task' }
"uninstalled cleanly"
