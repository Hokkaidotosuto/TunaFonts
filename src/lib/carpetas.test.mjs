import test from "node:test";
import assert from "node:assert/strict";
import {
  limpiarRuta,
  claveCarpeta,
  enSubarbol,
  enCarpeta,
  puedeExcluirNodo,
  construirArbolCarpetas,
} from "./carpetas.js";

test("normaliza prefijos extendidos, UNC, barras y mayúsculas como Rust", () => {
  assert.equal(limpiarRuta("\\\\?\\C:\\Fonts\\Archive\\"), "C:\\Fonts\\Archive");
  assert.equal(limpiarRuta("\\\\?\\UNC\\Server\\Share\\Fonts\\"), "\\\\Server\\Share\\Fonts");
  assert.equal(limpiarRuta("C:/Fonts/Archive/"), "C:\\Fonts\\Archive");
  assert.equal(limpiarRuta("C:\\"), "C:\\");
  assert.equal(claveCarpeta("\\\\?\\C:\\Fonts\\Archive"), claveCarpeta("c:\\fonts\\archive\\"));
  assert.equal(
    claveCarpeta("\\\\?\\UNC\\Server\\Share\\Fonts"),
    claveCarpeta("\\\\server\\share\\fonts\\"),
  );

  assert.equal(enSubarbol("\\\\?\\C:\\Fonts\\Archive\\sub\\a.ttf", ["C:\\Fonts\\Archive"]), true);
  assert.equal(enSubarbol("C:\\Fonts\\Archive\\a.ttf", ["\\\\?\\C:\\Fonts\\Archive"]), true);
  assert.equal(enSubarbol("C:\\Fonts\\Archive-New\\a.ttf", ["C:\\Fonts\\Archive"]), false);
  assert.equal(enSubarbol("\\\\?\\UNC\\Srv\\Share\\A\\f.ttf", ["\\\\srv\\share\\a"]), true);
});

test("raíces solapadas cuentan en todas las raíces sin depender del orden y bloquean botones inválidos", () => {
  const fuentes = [
    {
      nombre: "Demo",
      archivos: [
        "C:\\Fonts\\A\\B\\demo.ttf",
        "C:\\Fonts\\A\\B\\C\\nested.ttf",
        "C:\\Fonts\\A\\Otro\\otro.ttf",
        "C:\\Fonts\\A-2\\hermana.ttf",
      ],
      apagados: [],
    },
  ];
  const raizPadre = { ruta: "C:\\Fonts", nombre: "fonts" };
  const raizHija = { ruta: "C:\\Fonts\\A\\B", nombre: "a\\b" };

  for (const ordenRaices of [
    [raizPadre, raizHija],
    [raizHija, raizPadre],
  ]) {
    const arbol = construirArbolCarpetas(ordenRaices, fuentes, []);
    const nodoPadre = arbol.find((n) => claveCarpeta(n.ruta) === "c:\\fonts");
    const nodoHija = arbol.find((n) => claveCarpeta(n.ruta) === "c:\\fonts\\a\\b");

    // Ambas raíces reflejan la familia y coinciden con enCarpeta().
    assert.equal(nodoPadre.cuenta, 1);
    assert.equal(nodoPadre.total, 4);
    assert.equal(nodoHija.cuenta, 1);
    assert.equal(nodoHija.total, 2);
    assert.equal(enCarpeta(fuentes[0], raizPadre.ruta, []), true);
    assert.equal(enCarpeta(fuentes[0], raizHija.ruta, []), true);

    // Raíces y ancestros de otra raíz no ofrecen botón de excluir.
    assert.equal(nodoPadre.puedeExcluir, false);
    assert.equal(nodoHija.puedeExcluir, false);

    const nodoA = nodoPadre.hijos.find((h) => h.nombre === "A");
    const nodoB = nodoA.hijos.find((h) => h.nombre === "B");
    const nodoC = nodoB.hijos.find((h) => h.nombre === "C");
    const nodoOtro = nodoA.hijos.find((h) => h.nombre === "Otro");
    const nodoHermana = nodoPadre.hijos.find((h) => h.nombre === "A-2");

    assert.equal(nodoA.puedeExcluir, false);
    assert.equal(nodoB.puedeExcluir, false);
    assert.equal(nodoC.puedeExcluir, true);
    assert.equal(nodoOtro.puedeExcluir, true);
    assert.equal(nodoHermana.puedeExcluir, true);

    const nodoHijaC = nodoHija.hijos.find((h) => h.nombre === "C");
    assert.equal(nodoHijaC.puedeExcluir, true);
  }
});

test("exclusiones con prefijo extendido ocultan fuentes en lista y árbol sin tocar hermanas", () => {
  const fuentes = [
    {
      nombre: "Gochi",
      archivos: ["C:\\Fonts\\Archive\\a.ttf", "\\\\?\\C:\\Fonts\\Archive-New\\b.ttf"],
      apagados: ["\\\\?\\C:\\Fonts\\Archive-New\\b.ttf"],
    },
  ];
  const carpetas = [{ ruta: "C:\\Fonts", nombre: "fonts" }];
  const excluidas = [{ ruta: "\\\\?\\C:\\Fonts\\Archive", nombre: "fonts\\archive" }];

  assert.equal(enCarpeta(fuentes[0], "C:\\Fonts\\Archive", excluidas), false);
  assert.equal(enCarpeta(fuentes[0], "C:\\Fonts\\Archive-New", excluidas), true);
  assert.equal(enCarpeta(fuentes[0], "C:\\Fonts", excluidas), true);

  const [raiz] = construirArbolCarpetas(carpetas, fuentes, excluidas);
  assert.equal(raiz.cuenta, 1);
  assert.equal(raiz.total, 1);
  assert.equal(raiz.activos, 0);
  assert.equal(raiz.estado, "nada");
  assert.deepEqual(
    raiz.hijos.map((h) => h.nombre),
    ["Archive-New"],
  );
  assert.equal(puedeExcluirNodo("\\\\?\\C:\\Fonts\\Archive-New", 1, carpetas), true);
});
