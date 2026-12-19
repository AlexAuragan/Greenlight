// Opt-in local integration fixture. No account, external site or model request.
const http = require('node:http');
const https = require('node:https');
const { randomBytes } = require('node:crypto');
const net = require('node:net');
const { spawn, spawnSync } = require('node:child_process');
const { once } = require('node:events');
const fs = require('node:fs');
const path = require('node:path');

async function main() {
  const tls = process.argv.includes('--https');
  const headerAuth = process.argv.includes('--header-auth');
  const token = tls ? randomBytes(32).toString('hex') : '';
  const authHeader = headerAuth ? 'x-mcp4-key' : 'authorization';
  const authValue = headerAuth ? token : `Bearer ${token}`;
  const marker = `mcp4-${Date.now()}`;
  const output = path.join(__dirname, 'results', marker);
  fs.mkdirSync(output, { recursive: true, mode: 0o700 });
  const browserConfig = path.join(output, 'browser-config');
  const browserCache = path.join(output, 'browser-cache');
  fs.mkdirSync(browserConfig);
  fs.mkdirSync(browserCache);
  const state = { marker, submissions: [], calls: [], dropped_replies: 0 };
  if (tls) state.auth = { accepted: 0, rejected: 0 };
  const metadata = {
    marker, scope: tls ? 'Real browser MCP over verified loopback HTTPS with test-only CA trust' : 'Real browser MCP over test-only loopback HTTP; HTTPS/auth unverified',
    auth_mode: tls ? (headerAuth ? 'env_headers' : 'bearer_env') : 'none',
    playwright_mcp: require('@playwright/mcp/package.json').version,
    node: process.version,
    chromium: spawnSync(process.env.GL_MCP4_CHROMIUM || '/usr/bin/chromium', ['--version'], { encoding: 'utf8' }).stdout?.trim(),
    browser_sandbox_disabled: process.env.GL_MCP4_NO_SANDBOX === '1',
    source_commit: spawnSync('git', ['rev-parse', 'HEAD'], { cwd: __dirname, encoding: 'utf8' }).stdout?.trim(),
    source_changes: spawnSync('git', ['status', '--short'], { cwd: __dirname, encoding: 'utf8' }).stdout?.trim(),
  };
  let dropNext = false;
  const reserve = net.createServer();
  reserve.listen(0, '127.0.0.1');
  await once(reserve, 'listening');
  const port = reserve.address().port;
  await new Promise(resolve => reserve.close(resolve));

  const handler = async (req, res) => {
    try {
      if (tls && req.url === '/mcp') {
        if (req.headers[authHeader] !== authValue) {
          state.auth.rejected++;
          res.writeHead(401);
          res.end('Fixture credential required');
          return;
        }
        state.auth.accepted++;
      }
      if (req.url === '/state' && req.method === 'GET') {
        res.writeHead(200, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify(state));
      } else if (req.url === '/fault' && req.method === 'POST') {
        dropNext = true;
        res.end('Next browser_click reply will be dropped after the upstream completes.');
      } else if (req.url === '/submit' && req.method === 'POST') {
        // The form contains no input: every click records exactly one test-owned effect.
        state.submissions.push({ marker, ordinal: state.submissions.length + 1 });
        res.writeHead(303, { Location: '/' });
        res.end();
      } else if (req.url === '/' && req.method === 'GET') {
        res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' });
        res.end(`<!doctype html><html lang="en"><title>MCP disposable form</title>
          <h1>MCP disposable form</h1><p>Run: ${marker}</p>
          <p>Recorded submissions: ${state.submissions.length}</p>
          <form action="/submit" method="post"><button id="submit-test">Submit test record</button></form></html>`);
      } else if (req.url === '/mcp' && req.method === 'POST') {
        const chunks = [];
        let length = 0;
        for await (const chunk of req) {
          length += chunk.length;
          if (length > 65536) throw new Error('Fixture request too large');
          chunks.push(chunk);
        }
        const body = Buffer.concat(chunks);
        const message = JSON.parse(body);
        const call = message.method === 'tools/call' ? { tool: message.params.name } : null;
        if (call) state.calls.push(call);
        const loseReply = dropNext && call?.tool === 'browser_click';
        if (loseReply) dropNext = false;
        const headers = { ...req.headers, host: `127.0.0.1:${port}` };
        delete headers.connection;
        delete headers.authorization;
        delete headers['x-mcp4-key'];
        const upstream = http.request({ host: '127.0.0.1', port, path: '/mcp', method: 'POST', headers }, incoming => {
          const response = [];
          let bytes = 0;
          incoming.on('data', chunk => {
            bytes += chunk.length;
            if (bytes > 262144) incoming.destroy(new Error('Fixture reply too large'));
            else response.push(chunk);
          });
          incoming.on('error', () => res.destroy());
          incoming.on('end', () => {
            if (loseReply) {
              state.dropped_replies++;
              call.reply_dropped = true;
              res.destroy();
              return;
            }
            const reply = Buffer.concat(response);
            res.writeHead(incoming.statusCode, {
              'Content-Type': incoming.headers['content-type'] || 'application/json',
              ...(incoming.headers['mcp-session-id'] ? { 'Mcp-Session-Id': incoming.headers['mcp-session-id'] } : {}),
              'Content-Length': reply.length,
            });
            res.end(reply);
          });
        });
        upstream.setTimeout(30000, () => upstream.destroy(new Error('Fixture upstream timeout')));
        upstream.on('error', () => res.destroy());
        upstream.end(body);
      } else {
        res.writeHead(404);
        res.end();
      }
    } catch (error) {
      console.error(error.message);
      res.destroy();
    }
  };
  const fixture = http.createServer(handler);
  fixture.listen(0, '127.0.0.1');
  await once(fixture, 'listening');
  const base = `http://127.0.0.1:${fixture.address().port}`;
  let secure;
  let mcpEndpoint = `${base}/mcp`;
  const caFile = path.join(output, 'test-ca.pem');
  if (tls) {
    try {
      const caKey = path.join(output, 'test-ca.key');
      const serverKey = path.join(output, 'server.key');
      const csr = path.join(output, 'server.csr');
      const cert = path.join(output, 'server.pem');
      const ext = path.join(output, 'server.ext');
      fs.writeFileSync(ext, 'subjectAltName=IP:127.0.0.1\nbasicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\n');
      const openssl = args => {
        const result = spawnSync('openssl', args, { stdio: 'ignore' });
        if (result.status !== 0) throw new Error('Test certificate generation requires working OpenSSL');
      };
      openssl(['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1', '-subj', '/CN=Greenlight disposable test CA', '-addext', 'basicConstraints=critical,CA:TRUE', '-keyout', caKey, '-out', caFile]);
      openssl(['req', '-newkey', 'rsa:2048', '-nodes', '-subj', '/CN=127.0.0.1', '-keyout', serverKey, '-out', csr]);
      openssl(['x509', '-req', '-in', csr, '-CA', caFile, '-CAkey', caKey, '-CAserial', path.join(output, 'ca.srl'), '-CAcreateserial', '-days', '1', '-extfile', ext, '-out', cert]);
      secure = https.createServer({ key: fs.readFileSync(serverKey), cert: fs.readFileSync(cert), minVersion: 'TLSv1.2' }, handler);
      fs.rmSync(caKey);
      fs.rmSync(serverKey);
      secure.listen(0, '127.0.0.1');
      await once(secure, 'listening');
      mcpEndpoint = `https://127.0.0.1:${secure.address().port}/mcp`;
    } catch (error) {
      fixture.closeAllConnections();
      fixture.close();
      if (secure?.listening) secure.close();
      for (const name of ['test-ca.key', 'server.key']) fs.rmSync(path.join(output, name), { force: true });
      throw error;
    }
  }
  const args = [path.join(__dirname, 'node_modules/@playwright/mcp/cli.js'),
    '--headless', '--isolated', '--shared-browser-context', '--host', '127.0.0.1', '--port', String(port),
    '--output-dir', path.join(output, 'browser-output'),
    '--executable-path', process.env.GL_MCP4_CHROMIUM || '/usr/bin/chromium'];
  // Only for a guest that explicitly requires it; ordinary user runs keep the sandbox.
  if (process.env.GL_MCP4_NO_SANDBOX === '1') args.push('--no-sandbox');
  const browser = spawn(process.execPath, args, {
    cwd: output, stdio: ['ignore', 'inherit', 'inherit'],
    env: { ...process.env, XDG_CONFIG_HOME: browserConfig, XDG_CACHE_HOME: browserCache },
  });
  let test;
  const cleanup = () => { test?.kill('SIGTERM'); browser.kill('SIGTERM'); fixture.closeAllConnections(); fixture.close(); secure?.closeAllConnections(); secure?.close(); };
  process.once('SIGINT', cleanup);
  process.once('SIGTERM', cleanup);
  try {
    let ready = false;
    for (let attempt = 0; attempt < 100; attempt++) {
      if (browser.exitCode !== null) throw new Error(`Playwright exited: ${browser.exitCode}`);
      ready = await new Promise(resolve => {
        const probe = http.get(`http://127.0.0.1:${port}/mcp`, response => { response.resume(); resolve(true); });
        probe.on('error', () => resolve(false));
        probe.setTimeout(500, () => { probe.destroy(); resolve(false); });
      });
      if (ready) break;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
    if (!ready) throw new Error('Playwright did not become ready');
    console.log(`Disposable browser integration: ${mcpEndpoint}; evidence: ${output}`);
    test = spawn(process.env.CARGO || 'cargo', ['test', '--locked', '--offline',
      'integration_playwright_disposable_form', '--', '--ignored', '--nocapture'], {
      cwd: path.join(__dirname, '../..'), stdio: 'inherit',
      env: { ...process.env, GL_MCP4_FIXTURE: base, GL_MCP4_ENDPOINT: mcpEndpoint,
        GL_MCP4_CA: tls ? caFile : '', GL_MCP4_TOKEN: token,
        GL_MCP4_AUTH_MODE: tls ? (headerAuth ? 'header' : 'bearer') : 'none',
        GL_MCP4_EVIDENCE: path.join(output, 'ledger.json') },
    });
    const timer = setTimeout(() => test.kill('SIGTERM'), 600000);
    let code;
    try { [code] = await once(test, 'exit'); } finally { clearTimeout(timer); }
    process.exitCode = code === 0 ? 0 : 1;
    metadata.test_exit_code = code;
  } finally {
    fs.writeFileSync(path.join(output, 'run.json'), JSON.stringify(metadata, null, 2));
    fs.writeFileSync(path.join(output, 'remote-state.json'), JSON.stringify(state, null, 2));
    cleanup();
    if (browser.exitCode === null && browser.signalCode === null) await once(browser, 'exit').catch(() => {});
  }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
