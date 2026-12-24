#pragma once

#include <QAbstractListModel>
#include <QSortFilterProxyModel>
#include <qqmlregistration.h>

/// The items of the list, in the order in which they were added.
class Items : public QAbstractListModel
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(int open READ open NOTIFY changed)
    Q_PROPERTY(int done READ done NOTIFY changed)

public:
    enum Role { TextRole = Qt::UserRole, DoneRole };

    using QAbstractListModel::QAbstractListModel;

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    bool setData(const QModelIndex &index, const QVariant &value, int role) override;
    bool removeRows(int row, int count, const QModelIndex &parent = {}) override;
    QHash<int, QByteArray> roleNames() const override;

    int open() const { return m_items.size() - m_done; }
    int done() const { return m_done; }

    Q_INVOKABLE void add(const QString &text);
    Q_INVOKABLE void clearDone();

signals:
    void changed();

private:
    struct Item { QString text; bool done = false; };
    QList<Item> m_items;
    int m_done = 0;
};

/// Those of the items that are shown.
class ShownItems : public QSortFilterProxyModel
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(Filter filter READ filter WRITE setFilter NOTIFY filterChanged)

public:
    enum Filter { All, Open, Done };
    Q_ENUM(Filter)

    using QSortFilterProxyModel::QSortFilterProxyModel;

    Filter filter() const { return m_filter; }
    void setFilter(Filter filter);

    /// Saves a text that was edited. Without a text, the item is deleted.
    Q_INVOKABLE void save(int row, const QString &text);
    Q_INVOKABLE void remove(int row) { removeRow(row); }

signals:
    void filterChanged();

protected:
    bool filterAcceptsRow(int row, const QModelIndex &parent) const override;

private:
    Filter m_filter = All;
};
