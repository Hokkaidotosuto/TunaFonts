// Normalización y árbol de carpetas vigiladas (Windows: mayúsculas, barras y prefijos \\?\ / UNC).

export function limpiarRuta(ruta) {
  let s = String(ruta ?? "").replace(/\//g, "\\");
  if (/^\\\\\?\\unc\\/i.test(s)) s = "\\\\" + s.slice(8);
  else if (s.startsWith("\\\\?\\")) s = s.slice(4);
  return /^[a-zA-Z]:\\+$/.test(s) ? s.slice(0, 3) : s.replace(/\\+$/, "");
}

export function claveCarpeta(ruta) {
  return limpiarRuta(ruta).toLowerCase();
}

export function prefijoCarpeta(ruta) {
  const k = claveCarpeta(ruta);
  return k.endsWith("\\") ? k : k + "\\";
}

export function enSubarbol(ruta, raices) {
  if (!raices?.length) return false;
  const k = claveCarpeta(ruta);
  return raices.some((r) => {
    const rk = claveCarpeta(typeof r === "string" ? r : r.ruta);
    if (k === rk) return true;
    const pref = rk.endsWith("\\") ? rk : rk + "\\";
    return k.startsWith(pref);
  });
}

export function enCarpeta(f, ruta, excluidas = []) {
  const prefijo = prefijoCarpeta(ruta);
  return f.archivos.some((a) => {
    const clave = claveCarpeta(a);
    return clave.startsWith(prefijo) && !enSubarbol(clave, excluidas);
  });
}

// Una subcarpeta solo se puede excluir si no es otra raíz vigilada ni contiene una.
export function puedeExcluirNodo(ruta, nivel, raices) {
  if (nivel <= 0) return false;
  const clave = claveCarpeta(ruta);
  const prefijo = prefijoCarpeta(ruta);
  return !raices.some((r) => {
    const rk = claveCarpeta(typeof r === "string" ? r : r.ruta);
    return rk === clave || rk.startsWith(prefijo);
  });
}

// Árbol de cada carpeta vigilada con sus subcarpetas: cuántas familias hay en
// cada rama y si sus archivos están todos activos, algunos o ninguno.
export function construirArbolCarpetas(carpetas, fuentesLista, excluidas = []) {
  const nuevo = (ruta, nombre) => ({ ruta, nombre, hijos: new Map(), fams: new Set(), total: 0, activos: 0 });
  const raices = carpetas.map((c) => {
    const ruta = limpiarRuta(c.ruta);
    return { ...nuevo(ruta, c.nombre), prefijo: prefijoCarpeta(ruta) };
  });
  const clavesExcluidas = excluidas.map((c) => claveCarpeta(typeof c === "string" ? c : c.ruta));
  const prefijosExcluidos = clavesExcluidas.map((k) => (k.endsWith("\\") ? k : k + "\\"));
  const estaExcluido = (al) =>
    clavesExcluidas.some((k, i) => al === k || al.startsWith(prefijosExcluidos[i]));

  for (const f of fuentesLista) {
    const apagados = new Set((f.apagados ?? []).map(claveCarpeta));
    for (const a of f.archivos) {
      const limpio = limpiarRuta(a);
      const al = limpio.toLowerCase();
      if (estaExcluido(al)) continue;
      const on = !apagados.has(al);
      for (const r of raices) {
        if (!al.startsWith(r.prefijo)) continue;
        const contar = (n) => {
          n.fams.add(f.nombre);
          n.total++;
          if (on) n.activos++;
        };
        contar(r);
        const trozos = limpio.slice(r.prefijo.length).split("\\");
        trozos.pop(); // el nombre del archivo
        let n = r;
        for (const trozo of trozos) {
          if (!trozo) continue;
          const k = trozo.toLowerCase();
          const base = n.ruta.endsWith("\\") ? n.ruta : n.ruta + "\\";
          if (!n.hijos.has(k)) n.hijos.set(k, nuevo(base + trozo, trozo));
          n = n.hijos.get(k);
          contar(n);
        }
      }
    }
  }

  const orden = (a, b) => a.nombre.localeCompare(b.nombre, undefined, { numeric: true, sensitivity: "base" });
  const cerrar = (n, nivel) => ({
    ruta: n.ruta,
    nombre: n.nombre,
    nivel,
    puedeExcluir: puedeExcluirNodo(n.ruta, nivel, carpetas),
    cuenta: n.fams.size,
    total: n.total,
    activos: n.activos,
    estado: !n.total ? "vacia" : n.activos === n.total ? "todo" : n.activos ? "parte" : "nada",
    hijos: [...n.hijos.values()].sort(orden).map((h) => cerrar(h, nivel + 1)),
  });
  return raices.map((r) => cerrar(r, 0));
}
