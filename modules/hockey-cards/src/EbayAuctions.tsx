import { useState, type FormEvent } from "react";

type Money = { value: string; currency: string };

type Auction = {
  itemId: string;
  title: string;
  url: string;
  endsAt: string | null;
  currentBid: Money | null;
  bidCount: number | null;
  condition: string | null;
  shipping: Money | null;
};

export type EbayAuctionSearch = (keywords: string) => Promise<Auction[]>;

function displayMoney(money: Money | null) {
  return money ? `${money.currency} ${money.value}` : "Unknown";
}

export function EbayAuctions({ search }: { search?: EbayAuctionSearch }) {
  const [keywords, setKeywords] = useState("");
  const [results, setResults] = useState<Auction[] | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!search || busy || !keywords.trim()) return;
    setBusy(true);
    setError("");
    setResults(null);
    try {
      setResults(await search(keywords.trim()));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not search eBay.");
    } finally {
      setBusy(false);
    }
  }

  if (!search) return <p>eBay auction search is unavailable until the server is configured.</p>;

  return (
    <section aria-label="eBay auction search">
      <form onSubmit={(event) => void submit(event)}>
        <label>
          Card keywords{" "}
          <input
            type="search"
            value={keywords}
            maxLength={100}
            placeholder="Tkachuk Allure 16-Bit B-11"
            onChange={(event) => setKeywords(event.target.value)}
            required
          />
        </label>{" "}
        <button disabled={busy || !keywords.trim()}>Search eBay</button>
      </form>
      <p>eBay US results for delivery to the COMC mailbox ZIP code, ending soonest.</p>
      {busy && <p role="status">Searching eBay…</p>}
      {error && <p role="alert">{error}</p>}
      {results?.length === 0 && <p role="status">No matching auctions found.</p>}
      {results && results.length > 0 && (
        <div className="comc-inventory-table">
          <table>
            <thead>
              <tr>
                <th scope="col">Listing</th>
                <th scope="col">Condition</th>
                <th scope="col">Current bid</th>
                <th scope="col">Bids</th>
                <th scope="col">Shipping estimate</th>
                <th scope="col">Ends</th>
              </tr>
            </thead>
            <tbody>
              {results.map((auction) => (
                <tr key={auction.itemId}>
                  <th scope="row">
                    <a href={auction.url} target="_blank" rel="noopener noreferrer">{auction.title}</a>
                  </th>
                  <td>{auction.condition ?? "Unknown"}</td>
                  <td>{displayMoney(auction.currentBid)}</td>
                  <td>{auction.bidCount ?? "Unknown"}</td>
                  <td>{displayMoney(auction.shipping)}</td>
                  <td>{auction.endsAt ? new Date(auction.endsAt).toLocaleString() : "Unknown"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}
