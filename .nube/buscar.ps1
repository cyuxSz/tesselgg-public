param([int]$Proceso)
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$raiz = [Windows.Automation.AutomationElement]::RootElement
$suyo = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ProcessIdProperty, $Proceso)
foreach ($v in $raiz.FindAll([Windows.Automation.TreeScope]::Children, $suyo)) {
  foreach ($e in $v.FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition)) {
    $r = $e.Current.BoundingRectangle
    if (-not $r.IsEmpty) { "{0}`t{1}`t{2}`t{3}`t{4}" -f [int]$r.X, [int]$r.Y, [int]$r.Width, [int]$r.Height, $e.Current.Name }
  }
}
