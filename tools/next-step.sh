#!/usr/bin/env bash
# Roda "Siga com a próxima etapa" até o roadmap não ter itens pendentes.
#
# Uso:
#   ./tools/next-step.sh [max_iteracoes] [session_id] [--commit] [--model ID]
#
# Sem session_id, cria uma sessão dedicada (ses_entitylang_<timestamp>) em vez
# de usar --continue, para não interferir na sessão interativa aberta.
#
# --commit roda ./tools/ci.sh e commita o item concluído em cada iteração;
# sem a flag, para na primeira iteração com árvore suja (guarda padrão).
#
# --model (ou NEXT_STEP_MODEL) força o modelo da sessão; use quando o modelo
# padrão do agente `build` estiver sem cota.
#
# Guardas: para quando o roadmap acaba, quando a árvore está suja, quando o
# primeiro item pendente não avança, quando o CI falha antes do commit e
# quando estoura o limite de iterações.
# `--auto` aprova permissões não negadas; remova a flag se quiser supervisão.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

max_iterations=10
session=""
commit=0
model="${NEXT_STEP_MODEL:-}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --commit)
      commit=1
      shift
      ;;
    --model)
      model="${2:?--model exige um valor}"
      shift 2
      ;;
    --model=*)
      model="${1#--model=}"
      shift
      ;;
    -h | --help)
      sed -n '2,22p' "$0"
      exit 0
      ;;
    *)
      if [[ "$1" =~ ^[0-9]+$ ]]; then
        max_iterations="$1"
      else
        session="$1"
      fi
      shift
      ;;
  esac
done

session="${session:-ses_entitylang_$(date +%Y%m%d%H%M%S)}"

pending() { grep -qE '^- \[ \]' docs/roadmap.md; }

for ((i = 1; i <= max_iterations; i++)); do
  if ! pending; then
    echo "roadmap sem itens pendentes; encerrando."
    exit 0
  fi

  if [[ -n "$(git status --porcelain)" ]]; then
    echo "árvore suja antes da iteração $i; commite ou guarde as mudanças." >&2
    exit 2
  fi

  item="$(grep -m1 -E '^- \[ \]' docs/roadmap.md)"
  echo "==> iteração $i: $item"

  run_args=(run --auto --session "$session" --title "entity-lang: etapa $i")
  if [[ -n "$model" ]]; then
    run_args+=(--model "$model")
  fi
  opencode "${run_args[@]}" "Siga com a próxima etapa" || exit 1

  next_item="$(grep -m1 -E '^- \[ \]' docs/roadmap.md || true)"
  if [[ "$next_item" == "$item" ]]; then
    echo "o item não avançou; interrompendo para revisão humana." >&2
    exit 3
  fi

  if [[ "$commit" == 1 ]] && [[ -n "$(git status --porcelain)" ]]; then
    echo "==> validando antes do commit"
    if ! ./tools/ci.sh; then
      echo "CI vermelho; mudanças mantidas para revisão." >&2
      exit 5
    fi

    subject="$(printf '%s' "${item#- \[ \] }" | tr -d '`' | cut -c1-60)"
    subject="${subject% *}"
    git add -A
    git commit -q \
      -m "feat: ${subject}" \
      -m "$item" \
      -m "Item do roadmap concluído por tools/next-step.sh."
    echo "==> commit: ${subject}"
  fi
done

echo "limite de $max_iterations iterações atingido." >&2
exit 4
