(() => {
  const send = (payload) =>
    window.__TAURI_INTERNALS__
      .invoke("comc_ingest", { run: __RUN__, page: __PAGE__, payload })
      .catch(() => {});
  let tries = 0;
  const read = () => {
    const nodes = [...document.querySelectorAll(".carddata")];
    if (!nodes.length && ++tries < 20) {
      setTimeout(read, 1000);
      return;
    }
    if (!nodes.length) {
      send({ error: "COMC page is blocked or the listing layout changed." });
      return;
    }
    try {
      if (nodes.length > 100)
        throw Error("COMC page exceeds the expected size.");
      const currency = __CURRENCY__;
      const rows = nodes.map((node) => {
        const link = node.querySelector("h3 a");
        const price = node.querySelector(".listprice a");
        const identity = price?.id.match(/^hp(\d+)_(\d+)_$/);
        const amount = price?.textContent.match(/\$([\d,]+(?:\.\d{1,2})?)/);
        if (!link || !identity || !amount)
          throw Error(
            "COMC product, condition or price could not be identified.",
          );
        const priceText = price.textContent;
        if (
          (/\bCAD\b|C\$/i.test(priceText) && currency !== "CAD") ||
          (/\bUSD\b|US\$/i.test(priceText) && currency !== "USD")
        )
          throw Error(
            "Browser currency differs from the confirmed pricing mode.",
          );
        const url = new URL(link.getAttribute("href"), location.origin);
        if (
          url.origin !== "https://www.comc.com" ||
          !url.pathname.startsWith("/Cards/Hockey/")
        )
          throw Error("Unexpected COMC card link.");
        const quantity = node
          .querySelector(".listprice .qty")
          ?.textContent.match(/\d+/);
        return {
          product_id: identity[1],
          condition: identity[2],
          title:
            `${node.querySelector(".description")?.textContent.trim() || ""} · ${link.textContent.trim()}`.slice(
              0,
              1024,
            ),
          url: url.origin + url.pathname,
          amount: amount[1].replaceAll(",", ""),
          currency,
          copies: quantity ? Number(quantity[0]) : null,
        };
      });
      const next = document.querySelector(
        "#ctl00_ContentPlaceHolder1_cmdNext_Bottom",
      );
      send({
        rows,
        next: next
          ? new URL(next.getAttribute("href"), location.origin).pathname
          : null,
      });
    } catch (e) {
      send({ error: e.message });
    }
  };
  setTimeout(read, 1200);
})();
