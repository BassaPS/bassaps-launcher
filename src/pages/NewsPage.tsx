import { BookOpen, ExternalLink, Pin, RefreshCw } from 'lucide-react';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { NewsReaderModal } from '../components/NewsReaderModal';
import { fetchNews, fetchNewsImage, openNewsArticle } from '../lib/ipc';
import type { TranslationKey } from '../lib/i18n';
import type { AppLanguage, NewsArticle } from '../types';

interface NewsPageProps {
  t: (key: TranslationKey) => string;
  language: AppLanguage;
}

const KIND_LABELS: Record<string, { ja: string; en: string }> = {
  notice: { ja: 'お知らせ', en: 'Notice' },
  event: { ja: 'イベント', en: 'Event' },
  info: { ja: '情報', en: 'Info' },
  maintenance: { ja: 'メンテナンス', en: 'Maintenance' },
  update: { ja: 'アップデート', en: 'Update' },
};

export function NewsPage({ t, language }: NewsPageProps) {
  const [source, setSource] = useState<'bassaps' | 'official'>('bassaps');
  const [kindFilter, setKindFilter] = useState<'all' | 'notice' | 'event' | 'info'>('all');
  const [articles, setArticles] = useState<NewsArticle[]>([]);
  const [images, setImages] = useState<Record<string, string>>({});
  const [selectedIndex, setSelectedIndex] = useState<number | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    setSelectedIndex(null);
    try {
      const list = await fetchNews(source, language);
      setArticles(list);
      const withImg = list.filter((a) => a.hasImage).slice(0, 16);
      for (const art of withImg) {
        const key = `${art.source}:${art.id}`;
        void fetchNewsImage(art.source, art.id)
          .then((uri) => {
            if (uri) {
              setImages((prev) => ({ ...prev, [key]: uri }));
            }
          })
          .catch(() => {});
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : t('newsLoadError'));
      setArticles([]);
    } finally {
      setLoading(false);
    }
  }, [source, language, t]);

  useEffect(() => {
    setKindFilter('all');
    void load();
  }, [load]);

  const visibleArticles = useMemo(() => {
    if (source !== 'official' || kindFilter === 'all') return articles;
    return articles.filter((a) => a.kind === kindFilter);
  }, [articles, source, kindFilter]);

  const formatKind = useCallback(
    (kind: string) => {
      const found = KIND_LABELS[kind];
      if (!found) return kind;
      return language === 'en' ? found.en : found.ja;
    },
    [language],
  );

  const activeArticle =
    selectedIndex !== null && selectedIndex >= 0 && selectedIndex < visibleArticles.length
      ? visibleArticles[selectedIndex]
      : null;

  return (
    <div className="bassaps-page bps-page-stack">
      <div className="bps-page-header">
        <div>
          <h1 className="bps-page-title">{t('newsHeading')}</h1>
          <p className="bps-page-subtitle">{t('newsSubheading')}</p>
        </div>
        <button
          type="button"
          className="bps-ghost-btn"
          disabled={loading}
          onClick={() => void load()}
        >
          <RefreshCw size={14} className={loading ? 'bps-spin' : ''} />
          <span>{t('refresh')}</span>
        </button>
      </div>

      <div className="bps-news-toolbar">
        <div className="bps-tabs" role="tablist">
          <button
            type="button"
            role="tab"
            aria-selected={source === 'bassaps'}
            className={`bps-tab-btn ${source === 'bassaps' ? 'active' : ''}`}
            onClick={() => setSource('bassaps')}
          >
            {t('newsTabBassaps')}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={source === 'official'}
            className={`bps-tab-btn ${source === 'official' ? 'active' : ''}`}
            onClick={() => setSource('official')}
          >
            {t('newsTabOfficial')}
          </button>
        </div>

        {source === 'official' && (
          <div className="bps-filter-pills" role="group" aria-label="Category filter">
            {(
              [
                { id: 'all', ja: 'すべて', en: 'All' },
                { id: 'notice', ja: 'お知らせ', en: 'Notice' },
                { id: 'event', ja: 'イベント', en: 'Event' },
                { id: 'info', ja: '情報', en: 'Info' },
              ] as const
            ).map((f) => (
              <button
                key={f.id}
                type="button"
                className={`bps-filter-pill ${kindFilter === f.id ? 'is-active' : ''}`}
                onClick={() => {
                  setSelectedIndex(null);
                  setKindFilter(f.id);
                }}
              >
                {language === 'en' ? f.en : f.ja}
              </button>
            ))}
          </div>
        )}
      </div>

      {error && (
        <div className="bps-feedback is-error" role="alert">
          {error}
        </div>
      )}

      {!loading && !error && visibleArticles.length === 0 ? (
        <section className="bassaps-panel bps-card">
          <p className="bps-muted">{t('newsEmpty')}</p>
        </section>
      ) : (
        <div className="bps-news-grid">
          {visibleArticles.map((article, idx) => {
            const imgSrc = images[`${article.source}:${article.id}`];
            return (
              <article
                key={`${article.source}:${article.id}`}
                className="bassaps-panel bps-news-card is-interactive"
                onClick={() => setSelectedIndex(idx)}
              >
                {imgSrc && (
                  <div className="bps-news-thumb">
                    <img src={imgSrc} alt="" loading="lazy" />
                  </div>
                )}
                <div className="bps-news-body">
                  <div className="bps-news-meta">
                    <span className="bps-preset-chip">{formatKind(article.kind)}</span>
                    {article.pinned && (
                      <span className="bps-pin-chip">
                        <Pin size={12} /> {t('newsPinned')}
                      </span>
                    )}
                    <span className="bps-mono bps-muted">{article.time}</span>
                  </div>
                  <h3>{article.title}</h3>
                  {article.intro && <p className="bps-muted bps-news-intro">{article.intro}</p>}
                  <div className="bps-news-card-actions">
                    <button
                      type="button"
                      className="bps-chip-link is-featured"
                      onClick={(e) => {
                        e.stopPropagation();
                        setSelectedIndex(idx);
                      }}
                    >
                      <BookOpen size={12} />
                      <span>{t('newsPreviewBtn')}</span>
                    </button>
                    <button
                      type="button"
                      className="bps-ext-link"
                      onClick={(e) => {
                        e.stopPropagation();
                        void openNewsArticle(article.source, article.id);
                      }}
                    >
                      <span>{t('newsOpenBrowser')}</span>
                      <ExternalLink size={12} />
                    </button>
                  </div>
                </div>
              </article>
            );
          })}
        </div>
      )}

      <NewsReaderModal
        article={activeArticle}
        coverImage={activeArticle ? images[`${activeArticle.source}:${activeArticle.id}`] : undefined}
        language={language}
        t={t}
        formatKind={formatKind}
        hasPrev={selectedIndex !== null && selectedIndex > 0}
        hasNext={selectedIndex !== null && selectedIndex < visibleArticles.length - 1}
        onPrev={() => setSelectedIndex((prev) => (prev !== null && prev > 0 ? prev - 1 : prev))}
        onNext={() =>
          setSelectedIndex((prev) =>
            prev !== null && prev < visibleArticles.length - 1 ? prev + 1 : prev,
          )
        }
        onClose={() => setSelectedIndex(null)}
      />
    </div>
  );
}
