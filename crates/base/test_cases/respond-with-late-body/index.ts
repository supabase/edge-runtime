// Answers immediately without reading the request body. The response body
// follows a moment later, so it is still in flight when the response head
// reaches the caller.
Deno.serve(() => {
  const body = new ReadableStream<Uint8Array>({
    async start(controller) {
      await new Promise((resolve) => setTimeout(resolve, 100));
      controller.enqueue(new TextEncoder().encode("payload too large"));
      controller.close();
    },
  });

  return new Response(body, { status: 413 });
});
