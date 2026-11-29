# Run from the repository root after obtaining production eBay developer keys.
# Inputs are prompted, never embedded in command history or persisted by this script.
$previousId = [Environment]::GetEnvironmentVariable('HCC_EBAY_CLIENT_ID', 'Process')
$previousSecret = [Environment]::GetEnvironmentVariable('HCC_EBAY_CLIENT_SECRET', 'Process')
$marketSecret = $null
try {
    $env:HCC_EBAY_CLIENT_ID = Read-Host 'eBay production Client ID'
    $marketSecret = Read-Host 'eBay production Client Secret' -AsSecureString
    $env:HCC_EBAY_CLIENT_SECRET = [System.Net.NetworkCredential]::new('', $marketSecret).Password
    npm run desktop
} finally {
    [Environment]::SetEnvironmentVariable('HCC_EBAY_CLIENT_ID', $previousId, 'Process')
    [Environment]::SetEnvironmentVariable('HCC_EBAY_CLIENT_SECRET', $previousSecret, 'Process')
    if ($null -ne $marketSecret) { $marketSecret.Dispose() }
    $previousSecret = $null
}
