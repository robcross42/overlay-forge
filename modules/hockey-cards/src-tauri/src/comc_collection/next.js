(() => {
  const expected =
    "javascript:__doPostBack('ctl00$ContentPlaceHolder1$gvInventory','Page$" +
    __PAGE__ +
    "')";
  const table = document.getElementById(
    "ctl00_ContentPlaceHolder1_gvInventory",
  );
  const link = [...(table?.querySelectorAll("a[href]") || [])].find(
    (a) => a.getAttribute("href").replace(/;\s*$/, "") === expected,
  );
  // Only the observed inventory pager is activated. Never edit a form field,
  // invoke Save/Actions, or construct/replay an arbitrary remote request.
  if (link) link.click();
})();
