[English](README.md) | **Português (Brasil)**

# Stremio Control Center

Painel de Windows, em Rust com egui, para rodar os serviços do fork e instalar nas TVs a partir de um lugar só. O worker em PowerShell vai dentro do executável, então não precisa de Python para abrir.

## Compilar e abrir

```powershell
cargo build --release
.\target\release\stremio-painel.exe
```

Em Configurações, escolha a pasta onde ficam os repositórios do fork (ou use `STREMIO_ROOT`).

## O que faz

- **Visão geral:** inicia, para e acompanha os serviços locais, com o status de cada porta.
- **Instalar na TV:** LG webOS (IP e senha do Developer Mode) ou Samsung Tizen (IP e perfil de assinatura).
- **Gerar pacotes:** o APK de Android e o zip portátil do app nativo de Windows.
- **Conta Stremio:** entra na conta e instala os addons locais (Torrentio, Subgen, TV ao vivo e outros), com o estado de cada servidor e addon. Se o IP do PC mudar, a sincronização troca o endereço antigo do mesmo addon em vez de deixar uma cópia sem resposta na conta.
- **Dependências:** tamanho em disco, download e remoção das dependências de cada serviço (npm, builds Rust, `.venv` do Subgen), do app da TV, da CLI webOS da LG e da CLI Tizen da Samsung.
- **Atividade:** logs de cada operação, com busca e erros destacados.

Os processos iniciados pelo painel ficam presos a Job Objects do Windows, então fechar o painel encerra a árvore inteira. Precisa do PowerShell 7 e das ferramentas que cada projeto usa. Os serviços em Python continuam precisando do próprio ambiente Python, e a instalação na TV precisa dos SDKs e de uma TV na rede.

## Projetos ausentes

Use Clonar na lista de servidores ou em Configurações › Projetos detectados. Sem Git instalado, o botão vira Baixar e o painel baixa e extrai o zip da branch padrão (sem histórico nem submódulos, então alguns projetos podem precisar de preparação extra). Pastas existentes nunca são substituídas. Acompanhe em Atividade.

## Torrentio em outros aparelhos

Para usar o Torrentio do fork em outro aparelho da mesma rede, abra `http://IP_DO_PC:7000/sort=qualitysmallest/configure` e instale na conta Stremio que o aparelho usa. O painel precisa continuar aberto no PC. Sem banco próprio (`DATABASE_URI` em Configurações), ele usa o catálogo público como fonte e aplica os filtros e a ordenação do fork localmente.
