import assert from "node:assert/strict";
import { test } from "node:test";
import { getStack, type StackId } from "./stacks.ts";

test("a project name with special characters stays one string", () => {
  const project = `a"b'c\\d$e#{f} é`;
  const cases: [StackId, string][] = [
    ["laravel", `MAIL_USERNAME="a\\"b'c\\\\d\\$e#{f} é"`],
    ["symfony", "smtp://a%22b'c%5Cd%24e%23%7Bf%7D%20%C3%A9:mailwerk@"],
    ["rails", `user_name: 'a"b\\'c\\\\d$e#{f} é'`],
    ["nodemailer", `user: "a\\"b'c\\\\d$e#{f} é"`],
    ["phoenix", `username: "a\\"b'c\\\\d$e\\#{f} é"`],
    ["spring", `username=a"b'c\\\\d$e#{f} \\u00e9`],
  ];
  for (const [stack, expected] of cases) {
    const snippets = getStack(stack)
      .steps(project, 2525)
      .map(({ snippet }) => snippet);
    assert.ok(snippets.join("\n").includes(expected), snippets.join("\n"));
  }
});

test("a plain name needs no quotes in .env", () => {
  const [step] = getStack("laravel").steps("my-project", 2525);
  assert.match(step.snippet, /^MAIL_USERNAME=my-project$/m);
});
