const $ = (id) => document.getElementById(id);
function downloads() {
  const url = "/tilerun/downloads/" + $("model").value + "/";
  for (const [dest, setting] of [
    ["face", "clockFormat"],
    ["field", "windowSize"],
  ]) {
    const name = $(setting).value + ".PRG";
    $(dest).href = url + name;
    $(dest).download = name;
    $(dest).textContent = "Download " + name + " ↓";
  }
}
for (const name of ["model", "clockFormat", "windowSize"])
  $(name).addEventListener("change", downloads);
downloads();
