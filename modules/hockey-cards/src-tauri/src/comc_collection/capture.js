(() => {
  const scan = __SCAN__;
  const page = __PAGE__;
  const dashboard = __DASHBOARD__;
  const send = (data) =>
    window.__TAURI_INTERNALS__
      .invoke("comc_collection_ingest", {
        scan,
        page,
        payload: JSON.stringify({ currency_conflict: false, ...data }),
      })
      .catch(() => {});
  let attempts = 0;
  const read = () => {
    try {
      const account = document
        .getElementById("userButton")
        ?.textContent.match(/Hello,\s*([^!]+)!/)?.[1]
        ?.trim();
      if (!account) {
        if (++attempts < 20) {
          setTimeout(read, 1000);
          return;
        }
        send({ error: "needs_sign_in" });
        return;
      }
      const currency_conflict = /\bCAD\b|C\$|\bEUR\b|€/.test(
        document.body.innerText,
      );
      if (dashboard) {
        const count = (label) => {
          const cell = [...document.querySelectorAll("td")].find(
            (n) => n.textContent.trim() === label,
          );
          const text = cell?.nextElementSibling?.textContent.trim();
          return text && /^\d[\d,]*$/.test(text)
            ? Number(text.replaceAll(",", ""))
            : null;
        };
        send({
          account,
          currency_conflict,
          total: count("Items in Inventory"),
          for_sale: count("Items For Sale"),
          not_for_sale: count("Items Not for Sale"),
        });
        return;
      }
      const table = document.getElementById(
        "ctl00_ContentPlaceHolder1_gvInventory",
      );
      const current = Number(
        document.getElementById("ctl00_ContentPlaceHolder1_txtGoTo")?.value ||
          "1",
      );
      if (!table || current !== page) {
        if (++attempts < 30) {
          setTimeout(read, 1000);
          return;
        }
        send({ error: "layout_or_page_timeout", account });
        return;
      }
      const filter = document.getElementById(
        "ctl00_ContentPlaceHolder1_ddlPriceSettings",
      );
      const search = document.getElementById(
        "ctl00_ContentPlaceHolder1_txtFilterResults",
      );
      if (!filter || !search || !table.textContent.includes("Asking Price"))
        throw Error("unsupported_layout");
      const inputs = [...table.querySelectorAll("input[id^='AP']")];
      if (inputs.length > 500) throw Error("page_limit");
      const rows = inputs.map((input) => {
        const item_id = input.id.match(/^AP(\d{1,20})$/)?.[1];
        if (!item_id) throw Error("item_identity");
        const row = [...table.rows].find((row) => row.contains(input));
        if (!row) throw Error("item_row");
        const link = [...row.querySelectorAll("a[href]")].find((a) => {
          const u = new URL(a.href, location.href);
          return (
            u.origin === "https://www.comc.com" &&
            u.pathname === `/item/${item_id}`
          );
        });
        const list = document.getElementById(`LP${item_id}`);
        const status = document
          .getElementById(`IS${item_id}`)
          ?.innerText.trim();
        if (!link || !list || !status || !row.cells[0])
          throw Error("item_fields");
        const title = row.cells[0].innerText
          .split("[wrong?]")[0]
          .replace(/\s+/g, " ")
          .trim();
        if (
          title.length > 1024 ||
          input.value.length > 40 ||
          list.value.length > 40
        )
          throw Error("field_limit");
        return {
          item_id,
          title,
          status,
          asking: input.value,
          list: list.value,
        };
      });
      const prefix =
        "javascript:__doPostBack('ctl00$ContentPlaceHolder1$gvInventory','Page$";
      const links = [...table.querySelectorAll("a[href]")]
        .map((a) => a.getAttribute("href").replace(/;\s*$/, ""))
        .filter((h) => h.includes("__doPostBack"));
      const numericPages = links
        .filter(
          (h) =>
            h.startsWith(prefix) && /^\d+'\)$/.test(h.slice(prefix.length)),
        )
        .map((h) => Number(h.slice(prefix.length, -2)));
      const next = numericPages.includes(page + 1);
      const paging_supported =
        links.length === numericPages.length &&
        (next || numericPages.every((n) => n <= page));
      send({
        account,
        currency_conflict,
        page: current,
        filter: filter.selectedOptions[0]?.textContent.trim(),
        search: search.value.trim(),
        rows,
        next,
        paging_supported,
      });
    } catch (error) {
      const codes = [
        "unsupported_layout",
        "page_limit",
        "item_identity",
        "item_fields",
        "item_row",
        "field_limit",
      ];
      send({
        error: codes.includes(error?.message)
          ? error.message
          : "unsupported_inventory_fields",
      });
    }
  };
  setTimeout(read, 2000);
})();
