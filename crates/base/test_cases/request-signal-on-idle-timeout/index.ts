let aborted = false;

Deno.serve(async (req) => {
  if (new URL(req.url).pathname.endsWith("/status")) {
    return Response.json({ aborted });
  }

  req.signal.addEventListener("abort", () => {
    aborted = true;
  });

  await new Promise((res) => setTimeout(res, 5000));
  return new Response("meow");
});
