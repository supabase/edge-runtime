// Fetches https://localhost:<x-port>, trusting the CA certificate sent as the
// request body, and relays the response text (or the error with a 500).
export default {
  async fetch(req: Request) {
    const port = req.headers.get("x-port");
    const client = Deno.createHttpClient({ caCerts: [await req.text()] });

    try {
      const resp = await fetch(`https://localhost:${port}`, { client });
      return new Response(await resp.text(), { status: resp.status });
    } catch (err) {
      return new Response(String(err), { status: 500 });
    } finally {
      client.close();
    }
  },
};
