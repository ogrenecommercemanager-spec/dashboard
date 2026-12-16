import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';

// Simulated mailbox only for the explicit, loopback demo. Do not send the
// emulator's list of other accounts' action codes to the dashboard.
const inbox: Plugin = {
  name: 'demo-oem-031-inbox',
  apply: 'serve',
  configureServer(server) {
    if (process.env.VITE_OWNER !== '1' || server.config.server.host !== '127.0.0.1') return;
    server.middlewares.use('/__test/inbox', async (req, res) => {
      res.setHeader('Cache-Control', 'no-store');
      try {
        if (
          req.method !== 'POST' ||
          req.socket.remoteAddress !== '127.0.0.1' ||
          req.headers.origin !== 'http://127.0.0.1:' + server.config.server.port
        )
          throw Error();
        const idToken = req.headers.authorization?.match(/^Bearer (.+)$/)?.[1];
        if (!idToken) throw Error();
        const emulator = 'http://127.0.0.1:19099';
        const response = await fetch(
          emulator + '/identitytoolkit.googleapis.com/v1/accounts:lookup?key=demo-only',
          {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ idToken }),
            redirect: 'error',
          },
        );
        const email = (await response.json()).users[0].email;
        if (!email) throw Error();
        const mailbox = await fetch(emulator + '/emulator/v1/projects/demo-oem-031/oobCodes', {
          redirect: 'error',
        });
        const codes = (await mailbox.json()).oobCodes as {
          email: string;
          requestType: string;
          oobCode: string;
        }[];
        const match = codes.reverse().find((c) => c.email === email && c.requestType === 'VERIFY_EMAIL');
        if (!match) throw Error();
        res.setHeader('Content-Type', 'application/json');
        res.end(JSON.stringify({ oobCode: match.oobCode }));
      } catch {
        res.statusCode = 403;
        res.end();
      }
    });
  },
};
export default defineConfig({
  plugins: [react(), inbox],
  server: { host: '0.0.0.0', port: 5173, proxy: { '/v1': process.env.OEM_API ?? 'http://api:8080' } },
});
