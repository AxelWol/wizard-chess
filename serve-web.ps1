# Serves .\dist on this computer only: http://localhost:8080
param([int]$Port = 8080)
$root = (Resolve-Path (Join-Path $PSScriptRoot 'dist')).Path
$types = @{ '.html' = 'text/html; charset=utf-8'; '.js' = 'text/javascript'; '.wasm' = 'application/wasm' }
$server = [Net.HttpListener]::new()
$server.Prefixes.Add("http://localhost:$Port/")
$server.Start()
Write-Host "Serving $root at http://localhost:$Port (Ctrl+C stops)"
try {
    while ($server.IsListening) {
        # Wait in short steps so Ctrl+C is noticed.
        $next = $server.GetContextAsync()
        while (-not $next.AsyncWaitHandle.WaitOne(300)) { }
        $c = $next.GetAwaiter().GetResult()
        try {
            $name = [Uri]::UnescapeDataString($c.Request.Url.AbsolutePath).TrimStart('/')
            if (-not $name) { $name = 'index.html' }
            $path = [IO.Path]::GetFullPath((Join-Path $root $name))
            if ($path.StartsWith("$root\") -and (Test-Path $path -PathType Leaf)) {
                $bytes = [IO.File]::ReadAllBytes($path)
                $type = $types[[IO.Path]::GetExtension($path)]
                $c.Response.ContentType = if ($type) { $type } else { 'application/octet-stream' }
                $c.Response.Headers.Add('Cache-Control', 'no-cache')
                $c.Response.ContentLength64 = $bytes.Length
                $c.Response.OutputStream.Write($bytes, 0, $bytes.Length)
            } else { $c.Response.StatusCode = 404 }
        } catch { Write-Warning $_ } finally { $c.Response.Close() }
    }
} finally { $server.Stop() }
