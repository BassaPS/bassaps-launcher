import {
  ChevronLeft,
  ChevronRight,
  ExternalLink,
  Loader2,
  Pin,
  X,
} from 'lucide-react';
import { Fragment, type ReactNode, useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  fetchNewsDetail,
  fetchNewsInlineImage,
  openExternalUrl,
  openNewsArticle,
} from '../lib/ipc';
import type { TranslationKey } from '../lib/i18n';
import type { AppLanguage, ArticleBlock, NewsArticle, NewsArticleDetail } from '../types';

interface NewsReaderModalProps {
  article: NewsArticle | null;
  coverImage?: string;
  language: AppLanguage;
  t: (key: TranslationKey) => string;
  formatKind: (kind: string) => string;
  hasPrev: boolean;
  hasNext: boolean;
  onPrev: () => void;
  onNext: () => void;
  onClose: () => void;
}

/**
 * Pure-React inline Markdown renderer (zero dangerouslySetInnerHTML).
 * Supports **bold**, `inline code`, and [label](https://...) links routed via Rust allowlist.
 */
function renderInlineMarkdown(text: string, onLinkClick: (href: string) => void): ReactNode[] {
  const tokenRe = /(\*\*[^*]+\*\*|`[^`]+`|\[[^\]]+\]\(https?:\/\/[^)\s]+\))/g;
  const out: ReactNode[] = [];
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  let keyIdx = 0;

  while ((match = tokenRe.exec(text)) !== null) {
    if (match.index > lastIndex) {
      out.push(text.slice(lastIndex, match.index));
    }
    const token = match[0];
    if (token.startsWith('**') && token.endsWith('**')) {
      out.push(<strong key={`b-${keyIdx++}`}>{token.slice(2, -2)}</strong>);
    } else if (token.startsWith('`') && token.endsWith('`')) {
      out.push(
        <code key={`c-${keyIdx++}`} className="bps-reader-code-inline">
          {token.slice(1, -1)}
        </code>,
      );
    } else if (token.startsWith('[')) {
      const m = /^\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)$/.exec(token);
      if (m) {
        const [, label, href] = m;
        out.push(
          <button
            key={`l-${keyIdx++}`}
            type="button"
            className="bps-reader-inline-link"
            onClick={() => onLinkClick(href)}
            title={href}
          >
            <span>{label}</span>
            <ExternalLink size={11} />
          </button>,
        );
      } else {
        out.push(token);
      }
    }
    lastIndex = tokenRe.lastIndex;
  }

  if (lastIndex < text.length) {
    out.push(text.slice(lastIndex));
  }
  return out;
}

function splitTableRow(line: string): string[] {
  return line
    .trim()
    .replace(/^\|/, '')
    .replace(/\|$/, '')
    .split('|')
    .map((cell) => cell.trim());
}

function isTableSeparator(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed.includes('|') || !trimmed.includes('-')) return false;
  return /^\|?[\s:|-]+\|?$/.test(trimmed);
}

/**
 * Safe pure-React block Markdown renderer for BASSAPS announcements.
 */
export function MarkdownArticle({
  markdown,
  onLinkClick,
}: {
  markdown: string;
  onLinkClick: (href: string) => void;
}) {
  const lines = markdown.replace(/\r\n/g, '\n').split('\n');
  const nodes: ReactNode[] = [];
  let i = 0;

  while (i < lines.length) {
    const raw = lines[i];
    const trimmed = raw.trim();

    if (!trimmed) {
      i += 1;
      continue;
    }

    // Fenced code block
    if (trimmed.startsWith('```')) {
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].trim().startsWith('```')) {
        codeLines.push(lines[i]);
        i += 1;
      }
      i += 1; // skip closing fence
      nodes.push(
        <pre key={`code-${i}`} className="bps-reader-pre">
          <code>{codeLines.join('\n')}</code>
        </pre>,
      );
      continue;
    }

    // Horizontal rule
    if (/^([-*_]){3,}$/.test(trimmed)) {
      nodes.push(<hr key={`hr-${i}`} className="bps-reader-hr" />);
      i += 1;
      continue;
    }

    // Headings (# .. ####)
    const headingMatch = /^(#{1,4})\s+(.+)$/.exec(trimmed);
    if (headingMatch) {
      const level = headingMatch[1].length;
      const content = renderInlineMarkdown(headingMatch[2], onLinkClick);
      if (level === 1) {
        nodes.push(
          <h2 key={`h-${i}`} className="bps-reader-h2">
            {content}
          </h2>,
        );
      } else if (level === 2) {
        nodes.push(
          <h3 key={`h-${i}`} className="bps-reader-h3">
            {content}
          </h3>,
        );
      } else {
        nodes.push(
          <h4 key={`h-${i}`} className="bps-reader-h4">
            {content}
          </h4>,
        );
      }
      i += 1;
      continue;
    }

    // Markdown table
    if (trimmed.includes('|') && i + 1 < lines.length && isTableSeparator(lines[i + 1])) {
      const headers = splitTableRow(lines[i]);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i].trim().includes('|') && lines[i].trim() !== '') {
        rows.push(splitTableRow(lines[i]));
        i += 1;
      }
      nodes.push(
        <div key={`tbl-${i}`} className="bps-reader-table-wrap">
          <table className="bps-reader-table">
            <thead>
              <tr>
                {headers.map((h, ci) => (
                  <th key={ci}>{renderInlineMarkdown(h, onLinkClick)}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map((r, ri) => (
                <tr key={ri}>
                  {headers.map((_, ci) => (
                    <td key={ci}>{renderInlineMarkdown(r[ci] ?? '', onLinkClick)}</td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>,
      );
      continue;
    }

    // Blockquote
    if (trimmed.startsWith('>')) {
      const qLines: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith('>')) {
        qLines.push(lines[i].trim().replace(/^>\s?/, ''));
        i += 1;
      }
      nodes.push(
        <blockquote key={`q-${i}`} className="bps-reader-quote">
          {qLines.map((ql, qi) => (
            <p key={qi}>{renderInlineMarkdown(ql, onLinkClick)}</p>
          ))}
        </blockquote>,
      );
      continue;
    }

    // Unordered list
    if (/^[-*+]\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^[-*+]\s+/.test(lines[i].trim())) {
        items.push(lines[i].trim().replace(/^[-*+]\s+/, ''));
        i += 1;
      }
      nodes.push(
        <ul key={`ul-${i}`} className="bps-reader-list">
          {items.map((item, li) => (
            <li key={li}>{renderInlineMarkdown(item, onLinkClick)}</li>
          ))}
        </ul>,
      );
      continue;
    }

    // Ordered list
    if (/^\d+\.\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
        items.push(lines[i].trim().replace(/^\d+\.\s+/, ''));
        i += 1;
      }
      nodes.push(
        <ol key={`ol-${i}`} className="bps-reader-list is-ordered">
          {items.map((item, li) => (
            <li key={li}>{renderInlineMarkdown(item, onLinkClick)}</li>
          ))}
        </ol>,
      );
      continue;
    }

    // Regular paragraph (merge consecutive plain lines)
    const paraLines: string[] = [];
    while (
      i < lines.length &&
      lines[i].trim() !== '' &&
      !lines[i].trim().startsWith('#') &&
      !lines[i].trim().startsWith('```') &&
      !lines[i].trim().startsWith('>') &&
      !/^[-*+]\s+/.test(lines[i].trim()) &&
      !/^\d+\.\s+/.test(lines[i].trim()) &&
      !/^([-*_]){3,}$/.test(lines[i].trim())
    ) {
      if (lines[i].trim().includes('|') && i + 1 < lines.length && isTableSeparator(lines[i + 1])) {
        break;
      }
      paraLines.push(lines[i].trim());
      i += 1;
    }
    nodes.push(
      <p key={`p-${i}`} className="bps-reader-p">
        {paraLines.map((pl, pi) => (
          <Fragment key={pi}>
            {pi > 0 && <br />}
            {renderInlineMarkdown(pl, onLinkClick)}
          </Fragment>
        ))}
      </p>,
    );
  }

  return <div className="bps-reader-prose">{nodes}</div>;
}

function StructuredBlocksArticle({
  blocks,
  inlineImages,
}: {
  blocks: ArticleBlock[];
  inlineImages: Record<string, string>;
}) {
  return (
    <div className="bps-reader-prose">
      {blocks.map((block, idx) => {
        switch (block.kind) {
          case 'heading':
            if (block.level <= 2) {
              return (
                <h3 key={idx} className="bps-reader-h3">
                  {block.text}
                </h3>
              );
            }
            return (
              <h4 key={idx} className="bps-reader-h4">
                {block.text}
              </h4>
            );
          case 'paragraph':
            return (
              <p key={idx} className="bps-reader-p">
                {block.text}
              </p>
            );
          case 'list':
            return block.ordered ? (
              <ol key={idx} className="bps-reader-list is-ordered">
                {block.items.map((item, li) => (
                  <li key={li}>{item}</li>
                ))}
              </ol>
            ) : (
              <ul key={idx} className="bps-reader-list">
                {block.items.map((item, li) => (
                  <li key={li}>{item}</li>
                ))}
              </ul>
            );
          case 'quote':
            return (
              <blockquote key={idx} className="bps-reader-quote">
                <p>{block.text}</p>
              </blockquote>
            );
          case 'divider':
            return <hr key={idx} className="bps-reader-hr" />;
          case 'image': {
            const src = inlineImages[block.image_key];
            return (
              <figure key={idx} className="bps-reader-figure">
                {src ? (
                  <img src={src} alt={block.alt ?? ''} loading="lazy" />
                ) : (
                  <div className="bps-reader-img-skeleton" aria-hidden="true" />
                )}
              </figure>
            );
          }
        }
      })}
    </div>
  );
}

export function NewsReaderModal({
  article,
  coverImage,
  language,
  t,
  formatKind,
  hasPrev,
  hasNext,
  onPrev,
  onNext,
  onClose,
}: NewsReaderModalProps) {
  const [detail, setDetail] = useState<NewsArticleDetail | null>(null);
  const [inlineImages, setInlineImages] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [linkNotice, setLinkNotice] = useState<string | null>(null);

  useEffect(() => {
    if (!article) return;
    let active = true;
    setLoading(true);
    setError(null);
    setLinkNotice(null);
    setDetail(null);
    setInlineImages({});

    void fetchNewsDetail(article.source, article.id, language)
      .then((loaded) => {
        if (!active) return;
        setDetail(loaded);
        for (const key of loaded.inlineImageKeys) {
          void fetchNewsInlineImage(loaded.source, key)
            .then((uri) => {
              if (active && uri) {
                setInlineImages((prev) => ({ ...prev, [key]: uri }));
              }
            })
            .catch(() => {});
        }
      })
      .catch((err) => {
        if (!active) return;
        setError(err instanceof Error ? err.message : t('newsDetailError'));
      })
      .finally(() => {
        if (active) setLoading(false);
      });

    return () => {
      active = false;
    };
  }, [article, language, t]);

  useEffect(() => {
    if (!article) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
      else if (e.key === 'ArrowLeft' && hasPrev) onPrev();
      else if (e.key === 'ArrowRight' && hasNext) onNext();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [article, hasPrev, hasNext, onPrev, onNext, onClose]);

  if (!article) return null;

  const handleLinkClick = (href: string) => {
    setLinkNotice(null);
    void openExternalUrl(href).catch(() => {
      void navigator.clipboard?.writeText(href).catch(() => {});
      setLinkNotice(
        language === 'en'
          ? `External link outside allowlist — copied URL: ${href}`
          : `許可リスト外のリンクのため URL をコピーしました: ${href}`,
      );
    });
  };

  const effectiveKind = detail?.kind ?? article.kind;
  const effectiveTitle = detail?.title ?? article.title;
  const effectiveTime = detail?.time ?? article.time;

  return createPortal(
    <div className="bps-modal-backdrop" role="presentation" onClick={onClose}>
      <div
        className="modal-box bps-modal bps-reader-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="news-reader-title"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="bps-reader-header">
          <div className="bps-reader-header-meta">
            <span className="bps-preset-chip">{formatKind(effectiveKind)}</span>
            {article.pinned && (
              <span className="bps-pin-chip">
                <Pin size={12} /> {t('newsPinned')}
              </span>
            )}
            <span className="bps-mono bps-muted">{effectiveTime}</span>
          </div>

          <div className="bps-reader-header-actions">
            <button
              type="button"
              className="bps-ghost-btn"
              onClick={() => void openNewsArticle(article.source, article.id)}
            >
              <span>{t('newsOpenBrowser')}</span>
              <ExternalLink size={13} />
            </button>
            <button
              type="button"
              className="bps-modal-close"
              onClick={onClose}
              aria-label={t('close')}
              title={t('close')}
            >
              <X size={15} strokeWidth={2.5} />
            </button>
          </div>
        </div>

        <div className="bps-reader-scroll">
          <h2 id="news-reader-title" className="bps-reader-title">
            {effectiveTitle}
          </h2>

          {coverImage && (
            <div className="bps-reader-cover">
              <img src={coverImage} alt="" />
            </div>
          )}

          {linkNotice && (
            <div className="bps-inline-alert" role="status">
              {linkNotice}
            </div>
          )}

          {loading ? (
            <div className="bps-reader-loading" role="status">
              <Loader2 size={18} className="bps-spin" />
              <span>{t('newsLoadingDetail')}</span>
            </div>
          ) : error ? (
            <div className="bps-reader-fallback">
              {article.intro && <p className="bps-reader-p">{article.intro}</p>}
              <div className="bps-inline-alert">{t('newsDetailError')}</div>
            </div>
          ) : detail ? (
            detail.format === 'markdown' && detail.markdown ? (
              <MarkdownArticle markdown={detail.markdown} onLinkClick={handleLinkClick} />
            ) : detail.blocks.length > 0 ? (
              <StructuredBlocksArticle blocks={detail.blocks} inlineImages={inlineImages} />
            ) : (
              <p className="bps-reader-p">{article.intro || t('newsEmpty')}</p>
            )
          ) : null}
        </div>

        <div className="bps-reader-footer">
          <div className="bps-step-actions">
            <button
              type="button"
              className="bps-ghost-btn"
              disabled={!hasPrev}
              onClick={onPrev}
            >
              <ChevronLeft size={14} />
              <span>{t('newsPrevArticle')}</span>
            </button>
            <button
              type="button"
              className="bps-ghost-btn"
              disabled={!hasNext}
              onClick={onNext}
            >
              <span>{t('newsNextArticle')}</span>
              <ChevronRight size={14} />
            </button>
          </div>

          <button type="button" className="btn btn-outline bps-btn-sm" onClick={onClose}>
            {t('close')}
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
