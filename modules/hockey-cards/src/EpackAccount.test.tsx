// @vitest-environment jsdom
import React from "react";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EpackAccount } from "./EpackAccount";
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke, isTauri: () => true }));
afterEach(() => {
  cleanup();
  invoke.mockReset();
});
const signedOut = {
  authenticated: false,
  verified_at: null,
  saved_credentials: false,
};
function fill() {
  fireEvent.change(screen.getByLabelText("Email / username"), {
    target: { value: "fixture@example.test" },
  });
  fireEvent.change(screen.getByLabelText("Password"), {
    target: { value: "fixture-password" },
  });
}
describe("account login and storage", () => {
  it("submits masked credentials with storage off by default and clears the password", async () => {
    invoke.mockImplementation(async (command) =>
      command === "epack_login"
        ? { ...signedOut, authenticated: true }
        : signedOut,
    );
    render(<EpackAccount />);
    await screen.findByText("Signed out of this app.");
    expect((screen.getByRole("checkbox") as HTMLInputElement).checked).toBe(
      false,
    );
    expect((screen.getByLabelText("Password") as HTMLInputElement).type).toBe(
      "password",
    );
    fill();
    fireEvent.click(screen.getByRole("button", { name: "Sign in to e-Pack" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("epack_login", {
        email: "fixture@example.test",
        password: "fixture-password",
        saveCredentials: false,
      }),
    );
    expect((screen.getByLabelText("Password") as HTMLInputElement).value).toBe(
      "",
    );
    expect(
      await screen.findByText("Session authenticated at last verification."),
    ).toBeTruthy();
  });
  it("supports opt-in save and reuses saved credentials without plaintext IPC", async () => {
    invoke.mockImplementation(async (command) =>
      command === "epack_auth_status"
        ? signedOut
        : { ...signedOut, saved_credentials: true, authenticated: true },
    );
    render(<EpackAccount />);
    await screen.findByText("Signed out of this app.");
    fill();
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByRole("button", { name: "Sign in to e-Pack" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "epack_login",
        expect.objectContaining({ saveCredentials: true }),
      ),
    );
    fireEvent.click(
      await screen.findByRole("button", {
        name: "Sign in with saved credentials",
      }),
    );
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("epack_login_saved"),
    );
    expect((screen.getByLabelText("Password") as HTMLInputElement).value).toBe(
      "",
    );
  });
  it("unchecking deletes saved credentials and Delete PII clears inputs and session", async () => {
    invoke.mockImplementation(async (command) =>
      command === "epack_auth_status"
        ? { ...signedOut, saved_credentials: true }
        : signedOut,
    );
    render(<EpackAccount />);
    await screen.findByRole("button", {
      name: "Sign in with saved credentials",
    });
    fireEvent.click(screen.getByRole("checkbox"));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("epack_forget_credentials"),
    );
    await waitFor(() =>
      expect((screen.getByRole("checkbox") as HTMLInputElement).checked).toBe(
        false,
      ),
    );
    fill();
    fireEvent.click(screen.getByRole("button", { name: "Delete PII" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("epack_delete_pii"),
    );
    expect((screen.getByLabelText("Password") as HTMLInputElement).value).toBe(
      "",
    );
    expect(
      (screen.getByLabelText("Email / username") as HTMLInputElement).value,
    ).toBe("");
    expect(await screen.findByText(/Account login data deleted/)).toBeTruthy();
  });
  it("does not echo rejected credentials or falsely confirm failed deletion", async () => {
    invoke.mockImplementation(async (command) => {
      if (command !== "epack_auth_status") throw new Error("fixture-password");
      return signedOut;
    });
    render(<EpackAccount />);
    await screen.findByText("Signed out of this app.");
    fill();
    fireEvent.click(screen.getByRole("button", { name: "Sign in to e-Pack" }));
    expect((await screen.findByRole("alert")).textContent).toContain(
      "Sign-in failed",
    );
    expect(screen.getByRole("alert").textContent).not.toContain(
      "fixture-password",
    );
    fireEvent.click(screen.getByRole("button", { name: "Delete PII" }));
    await waitFor(() =>
      expect(screen.getByRole("alert").textContent).toContain(
        "Account action failed",
      ),
    );
    expect(screen.queryByText(/Account login data deleted/)).toBeNull();
  });
});
