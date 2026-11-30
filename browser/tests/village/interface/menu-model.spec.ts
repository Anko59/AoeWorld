import { expect } from "@playwright/test";
import { test } from "../../../server.js";

test("fixed command pages preserve empty cells and reuse shortcuts across pages", async ({
  page,
}) => {
  await page.goto("/");
  const pages = await page.evaluate(async () => {
    const source = "/interface/menu/render.js";
    const { commandSlots } = await import(source);
    const commands = [
      { id: "research-masonry", page: 0, cell: "Q", key: "Q" },
      { id: "research-careening", page: 1, cell: "Q", key: "Q" },
      { id: "more-commands", page: 0, cell: "V", key: "V" },
      { id: "previous-commands", page: 1, cell: "V", key: "V" },
      { id: "delete-units", page: 1, cell: "B", key: "Delete" },
    ];
    return [undefined, 1, 2].map((page) => {
      const layout = commandSlots(commands, page);
      return {
        page: layout.page,
        slots: (layout.slots as ({ id: string } | undefined)[]).map(
          (command) => command?.id ?? null,
        ),
      };
    });
  });
  const empty = Array<null>(12).fill(null);
  const first = {
    page: 0,
    slots: ["research-masonry", ...empty, "more-commands", null],
  };
  const second = {
    page: 1,
    slots: [
      "research-careening",
      ...empty,
      "previous-commands",
      "delete-units",
    ],
  };
  expect(pages).toEqual([first, second, second]);
});
