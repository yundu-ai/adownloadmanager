-- Point seeded plugin rows at the real GitHub repository.
-- The canonical slug lives in packages/plugin-contract/src/site.ts
-- (GITHUB_REPO_SLUG); rows below store absolute URLs, so a repository move
-- needs a follow-up migration like this.

UPDATE plugins
SET repository_url = replace(
  repository_url,
  'https://github.com/adm-project/adownloadmanager',
  'https://github.com/yundu-ai/adownloadmanager'
)
WHERE repository_url LIKE 'https://github.com/adm-project/adownloadmanager%';
