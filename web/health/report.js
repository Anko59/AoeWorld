export async function reportStop(report) {
  const { token, reason, renderer, detail } = report;
  const headers = { 'content-type': 'application/json' };
  const tokenHeader = 'x-aoeworld-controller-token';
  if (token) headers[tokenHeader] = token;
  const truncated = typeof detail === 'string' ? detail.slice(0, 2000) : '';
  const body = { reason, renderer };
  if (truncated) body.detail = truncated;
  try {
    const request = {
      method: 'POST', mode: 'same-origin', headers, keepalive: true,
      body: JSON.stringify(body),
      signal: globalThis.AbortSignal?.timeout?.(8000),
    };
    const response = await fetch('/client/stop', request);
    // A match replacement can invalidate the most recent heartbeat's token.
    if (token && response.status === 403) {
      delete headers[tokenHeader];
      await fetch('/client/stop', request);
    }
  } catch { /* The banner is available even when telemetry cannot connect. */ }
}
