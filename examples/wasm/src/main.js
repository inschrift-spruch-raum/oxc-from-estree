const source = document.querySelector("#source");
const result = document.querySelector("#result");
const status = document.querySelector("#status");
const convertButton = document.querySelector("#convert");
let parseSync;
let generate;

function showError(error) {
  result.textContent = error instanceof Error ? error.stack ?? error.message : String(error);
}

function convert() {
  try {
    const sourceText = source.value;
    const { program, comments, errors } = parseSync("example.mjs", sourceText);
    if (errors.length > 0) {
      throw new Error(errors.map((error) => error.message).join("\n"));
    }
    result.textContent = generate(program, comments, sourceText);
    status.textContent = "解析和转换成功";
  } catch (error) {
    showError(error);
    status.textContent = "转换失败";
  }
}

convertButton.addEventListener("click", convert);

async function initialize() {
  try {
    const [parser, converter] = await Promise.all([
      import("oxc-parser"),
      import("../wasm/oxc_from_estree_wasm_example.wasip1-browser.js"),
    ]);
    parseSync = parser.parseSync;
    generate = converter.generate;
    convertButton.disabled = false;
    convert();
  } catch (error) {
    showError(error);
    status.textContent = "WASM 加载失败";
  }
}

initialize();
