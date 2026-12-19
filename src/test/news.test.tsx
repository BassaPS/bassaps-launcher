import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { MarkdownArticle } from '../components/NewsReaderModal';

describe('NewsReaderModal Markdown renderer', () => {
  it('renders headings, lists, tables, quotes, code, and invokes link callback safely', () => {
    const onLink = vi.fn();
    const md = [
      '## 主な機能',
      '',
      '完全新規設計の **BASSAPS Launcher** と `v1.2.1` です。',
      '',
      '- [Download Center](https://download.bassaps.com/)',
      '- 自動更新対応',
      '',
      '> 注意事項テキスト',
      '',
      '| 項目 | 値 |',
      '| --- | --- |',
      '| 接続先 | `http://hsr.bassaps.com:21000` |',
    ].join('\n');

    render(<MarkdownArticle markdown={md} onLinkClick={onLink} />);

    expect(screen.getByText('主な機能')).toBeInTheDocument();
    expect(screen.getByText('BASSAPS Launcher')).toBeInTheDocument();
    expect(screen.getByText('自動更新対応')).toBeInTheDocument();
    expect(screen.getByText('注意事項テキスト')).toBeInTheDocument();
    expect(screen.getByText('http://hsr.bassaps.com:21000')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Download Center/ }));
    expect(onLink).toHaveBeenCalledWith('https://download.bassaps.com/');
  });
});
